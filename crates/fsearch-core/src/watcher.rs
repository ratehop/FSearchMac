//! FSEvents watcher: keeps the in-memory index in sync with the filesystem.
use crate::Index;
use core_foundation::array::{CFArray, CFArrayRef};
use core_foundation::base::TCFType;
use core_foundation::string::CFString;
use std::ffi::{c_char, c_void, CStr};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};

#[repr(C)]
struct FSEventStreamContext {
    version: i64,
    info: *mut c_void,
    retain: *const c_void,
    release: *const c_void,
    copy_description: *const c_void,
}

type FSCallback = extern "C" fn(
    stream: *const c_void,
    client_info: *mut c_void,
    num_events: usize,
    event_paths: *mut c_void,
    event_flags: *const u32,
    event_ids: *const u64,
);

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn FSEventStreamCreate(
        allocator: *const c_void,
        callback: FSCallback,
        context: *mut FSEventStreamContext,
        paths_to_watch: *const c_void,
        since_when: u64,
        latency: f64,
        flags: u32,
    ) -> *mut c_void;
    fn FSEventStreamSetDispatchQueue(stream: *mut c_void, q: *mut c_void);
    fn FSEventStreamStart(stream: *mut c_void) -> bool;
    fn FSEventStreamStop(stream: *mut c_void);
    fn FSEventStreamInvalidate(stream: *mut c_void);
    fn FSEventStreamRelease(stream: *mut c_void);
    fn dispatch_queue_create(label: *const c_char, attr: *const c_void) -> *mut c_void;
}

/// The FSEvents callback only forwards the batch to the sync worker thread and returns
/// immediately, so CoreServices is never blocked and the UI thread never waits on I/O.
pub struct WatchCtx {
    pub tx: Sender<Vec<(String, u32, u64)>>,
}

extern "C" fn fs_callback(
    _stream: *const c_void,
    client_info: *mut c_void,
    num_events: usize,
    event_paths: *mut c_void,
    event_flags: *const u32,
    event_ids: *const u64,
) {
    if client_info.is_null() {
        return;
    }
    unsafe {
        let ctx = &*(client_info as *const WatchCtx);
        let paths = event_paths as *const *const c_char;
        let mut events: Vec<(String, u32, u64)> = Vec::with_capacity(num_events);
        for i in 0..num_events {
            let p = CStr::from_ptr(*paths.add(i)).to_string_lossy().into_owned();
            events.push((p, *event_flags.add(i), *event_ids.add(i)));
        }
        let _ = ctx.tx.send(events);
    }
}

/// Start watching `root` recursively with file-level events. `since_id` = last processed
/// FSEvents id (0 means "from now"). The stream lives until the process exits.
pub fn start_watcher(
    index: Arc<Mutex<Index>>,
    root: &str,
    since_id: u64,
    skip: Vec<String>,
) {
    let root_str = root.to_string();
    let cf = CFString::new(&root_str);
    let arr = CFArray::from_CFTypes(&[cf]);
    let arr_ref: CFArrayRef = arr.as_concrete_TypeRef();
    // Dedicated sync worker: applies events without holding the index lock across
    // filesystem I/O, so searching stays responsive even during a large replay.
    let (tx, rx) = mpsc::channel::<Vec<(String, u32, u64)>>();
    let worker_root = root_str.clone();
    let _ = std::thread::Builder::new()
        .name(format!("fsearch-sync {}", root_str))
        .spawn(move || {
            for batch in rx {
                crate::apply_events_async(&index, &worker_root, &batch, &skip);
            }
        });
    let ctx_ptr = Box::into_raw(Box::new(WatchCtx { tx }));
    let mut context = FSEventStreamContext {
        version: 0,
        info: ctx_ptr as *mut c_void,
        retain: std::ptr::null(),
        release: std::ptr::null(),
        copy_description: std::ptr::null(),
    };
    // kFSEventStreamCreateFlagNoDefer(0x2) | FileEvents(0x10); no UseCFTypes => char** paths
    let flags: u32 = 0x2 | 0x10;
    let since = if since_id == 0 { u64::MAX } else { since_id };
    let stream = unsafe {
        FSEventStreamCreate(std::ptr::null(), fs_callback, &mut context, arr_ref as *const c_void, since, 0.2, flags)
    };
    if stream.is_null() {
        eprintln!("[watcher] FSEventStreamCreate failed for {}", root);
        return;
    }
    unsafe {
        let q = dispatch_queue_create(std::ptr::null(), std::ptr::null());
        FSEventStreamSetDispatchQueue(stream, q);
        if !FSEventStreamStart(stream) {
            eprintln!("[watcher] FSEventStreamStart failed for {}", root);
        }
    }
    // Intentionally leaked: the stream must outlive this function for the process lifetime.
    std::mem::forget(stream);
    let _ = stream;
}
