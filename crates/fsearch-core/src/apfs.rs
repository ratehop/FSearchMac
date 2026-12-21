//! APFS / generic volume scanner built on getattrlistbulk(2).
use crate::store::*;
use std::ffi::{c_void, CString};

#[repr(C)]
#[derive(Clone, Copy)]
struct AttrList {
    bitmapcount: u16,
    reserved: u16,
    commonattr: u32,
    volattr: u32,
    dirattr: u32,
    fileattr: u32,
    forkattr: u32,
}

const ATTR_CMN_NAME: u32 = 0x0000_0001;
const ATTR_CMN_OBJTYPE: u32 = 0x0000_0008;
const ATTR_CMN_MODTIME: u32 = 0x0000_0400;
const ATTR_CMN_RETURNED_ATTRS: u32 = 0x8000_0000;
const ATTR_FILE_DATALENGTH: u32 = 0x0000_0200;
const FS_OBJTYPE_DIR: u32 = 2;
const FS_OBJTYPE_LNK: u32 = 5;

unsafe extern "C" {
    fn getattrlistbulk(
        dirfd: i32,
        attrl: *mut AttrList,
        attr_buf: *mut c_void,
        attr_buf_size: usize,
        options: u64,
    ) -> i32;
}

#[inline]
fn rd_u32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
#[inline]
fn rd_i32(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
#[inline]
fn rd_u64(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes([
        b[o], b[o + 1], b[o + 2], b[o + 3], b[o + 4], b[o + 5], b[o + 6], b[o + 7],
    ])
}

/// Directories that must not be descended into when scanning `/`.
pub fn default_skip_prefixes() -> Vec<String> {
    vec![
        "/System/Volumes",
        "/Volumes",
        "/dev",
        "/net",
        "/home",
        "/cores",
        "/private/var/vm",
        "/.Spotlight-V100",
        "/.fseventsd",
        "/.Trashes",
    ]
    .into_iter()
    .map(|s| s.to_string())
    .collect()
}

pub fn should_skip(path: &str, prefixes: &[String]) -> bool {
    // iCloud Drive lives inside ~/Library/Mobile Documents: it is user content even though
    // ~/Library itself is excluded from indexing.
    if path.contains("/Library/Mobile Documents") {
        return false;
    }
    for p in prefixes {
        if path == p.as_str() {
            return true;
        }
        if path.len() > p.len() && path.starts_with(p.as_str()) && path.as_bytes()[p.len()] == b'/' {
            return true;
        }
    }
    false
}

/// Scan a directory tree using getattrlistbulk. `skip` decides which absolute paths to skip.
/// Progress callback receives the number of entries indexed so far.
pub fn scan_volume<F: FnMut(usize)>(
    root: &str,
    skip: &[String],
    mut progress: F,
) -> Result<VolumeIndex, String> {
    let root_owned = if root == "/" { "/".to_string() } else { root.trim_end_matches('/').to_string() };
    let mut vi = VolumeIndex::new(&root_owned, VolKind::Apfs);
    let mut buf = vec![0u8; 512 * 1024];

    // stack of (abs_path, entry_id)
    let mut stack: Vec<(String, u32)> = vec![(root_owned.clone(), vi.root_id)];
    let mut since_progress = 0usize;

    while let Some((dir_path, dir_id)) = stack.pop() {
        let c = match CString::new(dir_path.as_bytes()) {
            Ok(c) => c,
            Err(_) => continue,
        };
        let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC) };
        if fd < 0 {
            continue;
        }
        loop {
            let mut al = AttrList {
                bitmapcount: 5,
                reserved: 0,
                commonattr: ATTR_CMN_NAME | ATTR_CMN_OBJTYPE | ATTR_CMN_MODTIME | ATTR_CMN_RETURNED_ATTRS,
                volattr: 0,
                dirattr: 0,
                fileattr: ATTR_FILE_DATALENGTH,
                forkattr: 0,
            };
            let ret = unsafe { getattrlistbulk(fd, &mut al, buf.as_mut_ptr() as *mut c_void, buf.len(), 0) };
            if ret <= 0 {
                break;
            }
            let mut p = 0usize;
            for _ in 0..ret {
                if p + 4 > buf.len() {
                    break;
                }
                let elen = rd_u32(&buf, p) as usize;
                if elen < 4 || p + elen > buf.len() {
                    break;
                }
                // [len u32][returned attrs header: 5 x u32 = 20 bytes]
                let ret_common = rd_u32(&buf, p + 4);
                let ret_file = rd_u32(&buf, p + 16);
                let mut q = p + 24;
                let mut name_off = 0usize;
                let mut name_len = 0usize;
                let mut objtype = 0u32;
                let mut mtime = 0i64;
                let mut size = 0u64;
                if ret_common & ATTR_CMN_NAME != 0 {
                    q = (q + 3) & !3;
                    let off = rd_i32(&buf, q) as isize;
                    let l = rd_u32(&buf, q + 4) as usize;
                    let start = q as isize + off;
                    if l > 0 && start >= 0 && start as usize + l <= p + elen {
                        name_off = start as usize;
                        name_len = l.saturating_sub(1); // strip trailing NUL
                    }
                    q += 8;
                }
                if ret_common & ATTR_CMN_OBJTYPE != 0 {
                    q = (q + 3) & !3;
                    objtype = rd_u32(&buf, q);
                    q += 4;
                }
                if ret_common & ATTR_CMN_MODTIME != 0 {
                    q = (q + 3) & !3;
                    if q + 16 <= p + elen {
                        mtime = rd_u64(&buf, q) as i64;
                    }
                    q += 16;
                }
                if ret_file & ATTR_FILE_DATALENGTH != 0 {
                    q = (q + 3) & !3;
                    if q + 8 <= p + elen {
                        size = rd_u64(&buf, q);
                    }
                }
                p += elen;
                if name_len == 0 {
                    continue;
                }
                let nb = &buf[name_off..name_off + name_len];
                if nb == b"." || nb == b".." {
                    continue;
                }
                let name = match std::str::from_utf8(nb) {
                    Ok(s) => s,
                    Err(_) => continue,
                };
                if is_appledouble(name) {
                    continue;
                }
                let is_dir = objtype == FS_OBJTYPE_DIR;
                let mut child_path = String::with_capacity(dir_path.len() + 1 + name.len());
                child_path.push_str(&dir_path);
                if !child_path.ends_with('/') {
                    child_path.push('/');
                }
                child_path.push_str(name);
                let junk = is_junk_path(&child_path, name, is_dir, size);
                let flags = F_ALIVE | if is_dir { F_DIR } else { 0 } | if junk { F_JUNK } else { 0 };
                let id = vi.insert_entry(dir_id, name, flags, size, mtime);
                if is_dir && objtype != FS_OBJTYPE_LNK && !should_skip(&child_path, skip) {
                    stack.push((child_path, id));
                }
                if vi.alive_count - since_progress >= 20000 {
                    since_progress = vi.alive_count;
                    progress(vi.alive_count);
                }
            }
        }
        unsafe { libc::close(fd) };
    }
    progress(vi.alive_count);
    Ok(vi)
}
