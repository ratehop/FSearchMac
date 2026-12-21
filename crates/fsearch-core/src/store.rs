//! In-memory file index: compact entries + name arena + directory tree.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

pub const F_DIR: u16 = 1;
pub const F_ALIVE: u16 = 2;
/// System / cache / app-internal / fragment file: hidden when the "Clean" toggle is on.
pub const F_JUNK: u16 = 4;
pub const NO_PARENT: u32 = u32::MAX;
pub const NO_ID: u32 = u32::MAX;

#[derive(Clone, Copy, Serialize, Deserialize, Debug)]
pub struct Entry {
    pub parent: u32,
    pub name_off: u32,
    pub name_len: u32,
    pub flags: u16,
    pub _pad: u16,
    pub size: u64,
    pub mtime: i64,
}

impl Entry {
    #[inline]
    pub fn is_dir(&self) -> bool {
        self.flags & F_DIR != 0
    }
    #[inline]
    pub fn is_alive(&self) -> bool {
        self.flags & F_ALIVE != 0
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub enum VolKind {
    Apfs,
    Ntfs,
}

#[derive(Serialize, Deserialize)]
pub struct VolumeSnapshot {
    pub root: String,
    pub kind: VolKind,
    pub entries: Vec<Entry>,
    pub names: Vec<u8>,
    pub root_id: u32,
    pub last_event_id: u64,
}

pub struct VolumeIndex {
    pub root: String,
    pub kind: VolKind,
    pub entries: Vec<Entry>,
    pub names: Vec<u8>,
    pub children: HashMap<u32, Vec<u32>>,
    pub free: Vec<u32>,
    pub root_id: u32,
    pub last_event_id: u64,
    pub alive_count: usize,
    /// true while a full scan is in progress (volume not yet searchable)
    pub scanning: bool,
}

impl VolumeIndex {
    pub fn new(root: &str, kind: VolKind) -> Self {
        let mut v = VolumeIndex {
            root: root.to_string(),
            kind,
            entries: Vec::new(),
            names: Vec::new(),
            children: HashMap::new(),
            free: Vec::new(),
            root_id: 0,
            last_event_id: 0,
            alive_count: 0,
            scanning: false,
        };
        let root_id = v.insert_entry(NO_PARENT, root, F_DIR | F_ALIVE, 0, 0);
        v.root_id = root_id;
        v
    }

    #[inline]
    pub fn name_bytes(&self, id: u32) -> &[u8] {
        let e = &self.entries[id as usize];
        let s = e.name_off as usize;
        &self.names[s..s + e.name_len as usize]
    }

    #[inline]
    pub fn name(&self, id: u32) -> &str {
        // SAFETY: all names are inserted from valid UTF-8 (String / from_utf8 checked)
        unsafe { std::str::from_utf8_unchecked(self.name_bytes(id)) }
    }

    /// Insert a new entry (name must be valid UTF-8). Returns its id.
    pub fn insert_entry(&mut self, parent: u32, name: &str, flags: u16, size: u64, mtime: i64) -> u32 {
        let name_off = self.names.len() as u32;
        self.names.extend_from_slice(name.as_bytes());
        let e = Entry {
            parent,
            name_off,
            name_len: name.len() as u32,
            flags,
            _pad: 0,
            size,
            mtime,
        };
        let id = if let Some(id) = self.free.pop() {
            self.entries[id as usize] = e;
            id
        } else {
            let id = self.entries.len() as u32;
            self.entries.push(e);
            id
        };
        if flags & F_ALIVE != 0 {
            self.alive_count += 1;
        }
        if parent != NO_PARENT {
            self.children.entry(parent).or_default().push(id);
        }
        id
    }

    /// Full path of an entry, e.g. `/Users/ratehop/foo.txt` or `/Volumes/gggggg/a/b`.
    pub fn path_of(&self, id: u32) -> String {
        let mut parts: Vec<&str> = Vec::with_capacity(16);
        let mut cur = id;
        let mut guard = 0;
        loop {
            let e = &self.entries[cur as usize];
            if e.parent == NO_PARENT {
                let root = self.name(cur);
                if root == "/" {
                    break;
                }
                parts.push(root);
                break;
            }
            parts.push(self.name(cur));
            cur = e.parent;
            guard += 1;
            if guard > 256 {
                break;
            }
        }
        let mut s = String::with_capacity(64);
        for (i, p) in parts.iter().rev().enumerate() {
            if i == 0 {
                s.push_str(p);
            } else {
                if !s.ends_with('/') {
                    s.push('/');
                }
                s.push_str(p);
            }
        }
        if s.is_empty() {
            s.push('/');
        }
        s
    }

    pub fn find_child(&self, dir: u32, name: &str) -> Option<u32> {
        let kids = self.children.get(&dir)?;
        for &k in kids {
            let e = &self.entries[k as usize];
            if e.is_alive() && self.name_bytes(k) == name.as_bytes() {
                return Some(k);
            }
        }
        None
    }

    /// Resolve an absolute path inside this volume to an entry id.
    pub fn lookup_path(&self, path: &str) -> Option<u32> {
        let root = self.root.as_str();
        let rel = if root == "/" {
            path.strip_prefix('/')?
        } else {
            let r = path.strip_prefix(root)?;
            r.strip_prefix('/').unwrap_or(r)
        };
        if rel.is_empty() {
            return Some(self.root_id);
        }
        let mut cur = self.root_id;
        for comp in rel.split('/') {
            if comp.is_empty() {
                continue;
            }
            cur = self.find_child(cur, comp)?;
        }
        Some(cur)
    }

    /// Mark an entry and all its descendants as dead. Returns number of removed entries.
    pub fn remove_subtree(&mut self, id: u32) -> usize {
        if id == self.root_id {
            return 0;
        }
        let mut removed = 0;
        let mut stack = vec![id];
        while let Some(cur) = stack.pop() {
            if cur == self.root_id || cur as usize >= self.entries.len() {
                continue;
            }
            if let Some(kids) = self.children.remove(&cur) {
                for k in kids {
                    if self.entries[k as usize].is_alive() {
                        stack.push(k);
                    }
                }
            }
            let e = &mut self.entries[cur as usize];
            if e.is_alive() {
                e.flags &= !F_ALIVE;
                self.alive_count = self.alive_count.saturating_sub(1);
                removed += 1;
            }
            self.free.push(cur);
        }
        removed
    }

    pub fn detach(&mut self, id: u32) {
        let parent = match self.entries.get(id as usize) {
            Some(e) => e.parent,
            None => return,
        };
        if parent == NO_PARENT {
            return;
        }
        if let Some(kids) = self.children.get_mut(&parent) {
            kids.retain(|&k| k != id);
            if kids.is_empty() {
                self.children.remove(&parent);
            }
        }
    }

    pub fn remove_path(&mut self, path: &str) -> usize {
        if let Some(id) = self.lookup_path(path) {
            if id == self.root_id {
                return 0;
            }
            let n = self.remove_subtree(id);
            self.detach(id);
            n
        } else {
            0
        }
    }

    /// Insert or update a single filesystem object (non-recursive).
    /// Returns (id, created).
    pub fn upsert_meta(&mut self, path: &str, is_dir: bool, size: u64, mtime: i64) -> Option<(u32, bool)> {
        let root = self.root.as_str();
        if path == root {
            return None;
        }
        let (parent_path, name) = match path.rfind('/') {
            Some(0) => ("/", &path[1..]),
            Some(i) => (&path[..i], &path[i + 1..]),
            None => return None,
        };
        if name.is_empty() {
            return None;
        }
        let parent_id = self.lookup_path(parent_path)?;
        if !self.entries[parent_id as usize].is_dir() {
            return None;
        }
        if let Some(id) = self.find_child(parent_id, name) {
            let e = &mut self.entries[id as usize];
            e.size = size;
            e.mtime = mtime;
            if is_dir {
                e.flags |= F_DIR;
            }
            Some((id, false))
        } else {
            let flags = F_ALIVE | if is_dir { F_DIR } else { 0 };
            let id = self.insert_entry(parent_id, name, flags, size, mtime);
            Some((id, true))
        }
    }

    pub fn to_snapshot(&self) -> VolumeSnapshot {
        VolumeSnapshot {
            root: self.root.clone(),
            kind: self.kind,
            entries: self.entries.clone(),
            names: self.names.clone(),
            root_id: self.root_id,
            last_event_id: self.last_event_id,
        }
    }

    pub fn from_snapshot(s: VolumeSnapshot) -> Self {
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        let mut alive_count = 0usize;
        for (i, e) in s.entries.iter().enumerate() {
            if e.is_alive() {
                alive_count += 1;
                if e.parent != NO_PARENT {
                    children.entry(e.parent).or_default().push(i as u32);
                }
            }
        }
        VolumeIndex {
            root: s.root,
            kind: s.kind,
            entries: s.entries,
            names: s.names,
            children,
            free: Vec::new(),
            root_id: s.root_id,
            last_event_id: s.last_event_id,
            alive_count,
            scanning: false,
        }
    }
}


// ---------------------------------------------------------------------------
// "Clean" filter: classify system / cache / app-internal / fragment entries
// ---------------------------------------------------------------------------

fn home_dir() -> &'static str {
    use std::sync::OnceLock;
    static HOME: OnceLock<String> = OnceLock::new();
    HOME.get_or_init(|| std::env::var("HOME").unwrap_or_default())
}

fn ext_lower(name: &str) -> Option<String> {
    let i = name.rfind('.')?;
    if i == 0 || i + 1 >= name.len() {
        return None;
    }
    Some(name[i + 1..].to_ascii_lowercase())
}

/// Decide whether a path is "junk" that the Clean toggle should hide.
/// Keeps real user files and applications (.app bundles, .exe, documents, media...).
pub fn is_junk_path(path: &str, name: &str, is_dir: bool, size: u64) -> bool {
    // hidden files / dot directories (.DS_Store, .git, .cache, ._* ...)
    if name.starts_with('.') {
        return true;
    }
    // anything inside an application / bundle / library container
    const BUNDLE_MARKERS: &[&str] = &[
        ".app/", ".framework/", ".bundle/", ".plugin/", ".kext/", ".xpc/", ".appex/", ".prefpane/",
        ".qlgenerator/", ".saver/", ".service/", ".lproj/", ".photoslibrary/", ".fcpbundle/",
        ".logicx/", ".band/", ".imovielibrary/", ".tvlibrary/", ".rtfd/", ".pages/", ".numbers/",
        ".key/", ".sparsebundle/", ".xcarchive/", ".playground/", ".scptd/", ".mdimporter/",
    ];
    for m in BUNDLE_MARKERS {
        if path.contains(m) {
            return true;
        }
    }
    // OS-owned trees
    const SYS_PREFIXES: &[&str] = &[
        "/System/", "/usr/", "/bin/", "/sbin/", "/private/", "/Library/", "/opt/", "/cores/", "/dev/",
    ];
    for p in SYS_PREFIXES {
        if path.starts_with(p) {
            return true;
        }
    }
    let home = home_dir();
    if !home.is_empty() {
        // ~/Library is app data/caches/preferences, except iCloud Drive documents
        let lib = format!("{}/Library/", home);
        let icloud = format!("{}/Library/Mobile Documents/", home);
        if path.starts_with(&lib) && !path.starts_with(&icloud) {
            return true;
        }
        // other users' home directories (keep /Users/Shared and the current user)
        if let Some(rest) = path.strip_prefix("/Users/") {
            if let Some(user) = rest.split('/').next() {
                let me = home.rsplit('/').next().unwrap_or("");
                if !user.is_empty() && user != me && user != "Shared" {
                    return true;
                }
            }
        }
    }
    // Windows leftovers on mounted NTFS volumes
    if path.starts_with("/Volumes/") {
        const WIN_JUNK: &[&str] = &[
            "$RECYCLE.BIN", "System Volume Information", "WindowsApps", "Program Files",
            "Program Files (x86)", "ProgramData", "Recovery", "PerfLogs", "MSOCache", "Config.Msi",
            "$WINDOWS.~BT", "$Windows.~WS", "Documents and Settings", "Windows", "$Extend",
            "DumpStack.log", "DumpStack.log.tmp", "pagefile.sys", "hiberfil.sys", "swapfile.sys",
        ];
        for comp in path.split('/') {
            if comp.is_empty() {
                continue;
            }
            if WIN_JUNK.contains(&comp) || comp.starts_with("found.") || comp == "found" {
                return true;
            }
        }
    }
    // cache / build directories anywhere
    if is_dir {
        const JUNK_DIRS: &[&str] = &[
            "node_modules", "__pycache__", "Caches", "GPUCache", "Code Cache", "Service Worker",
            "CrashReporter", "Crash Reports", "Thumbnails", "thumbnail", "DerivedData",
        ];
        if JUNK_DIRS.contains(&name) {
            return true;
        }
    }
    if !is_dir {
        // empty files (0 bytes) are almost always placeholders / fragments
        if size == 0 {
            return true;
        }
        if let Some(ext) = ext_lower(name) {
            const JUNK_EXTS: &[&str] = &[
                "tmp", "temp", "cache", "part", "crdownload", "download", "lock", "pid", "ds_store",
                "plist", "strings", "nib", "car", "metallib", "o", "obj", "dylib", "so", "a", "pyc",
                "pyo", "class", "swiftmodule", "swiftinterface", "log", "map", "thumbnails", "thumb",
                "db-shm", "db-wal",
                // source code / project / engine build artifacts (user request)
                "uasset", "umap", "dat", "dll", "json", "py", "md", "h", "hpp", "c", "cpp", "cc",
                "oso", "cubin", "ptx", "fatbin", "info", "pdb", "exp", "lib", "ini", "cfg", "toml",
                "yaml", "yml", "swift", "rs",
            ];
            if JUNK_EXTS.contains(&ext.as_str()) {
                return true;
            }
            // tiny images are icons / thumbnails / cache sprites
            const IMG_EXTS: &[&str] = &[
                "png", "jpg", "jpeg", "gif", "bmp", "ico", "icns", "tif", "tiff", "webp", "svg", "cur",
            ];
            if IMG_EXTS.contains(&ext.as_str()) && size < 16 * 1024 {
                return true;
            }
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Helpers shared by scanners
// ---------------------------------------------------------------------------

/// AppleDouble resource-fork sidecar files created by macOS on foreign volumes.
#[inline]
pub fn is_appledouble(name: &str) -> bool {
    name.starts_with("._")
}

/// NTFS internal metadata files at the volume root that should not be indexed.
pub fn is_ntfs_meta(name: &str) -> bool {
    matches!(
        name,
        "$MFT" | "$MFTMirr" | "$LogFile" | "$Volume" | "$AttrDef" | "$Bitmap" | "$Boot" | "$BadClus"
            | "$Secure" | "$UpCase" | "$Extend" | "$Deleted"
    )
}

/// Case-insensitive (ASCII) substring search over UTF-8 bytes.
#[inline]
pub fn contains_ci(hay: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    if needle.len() > hay.len() {
        return false;
    }
    let n0 = needle[0];
    let n0_lo = n0.to_ascii_lowercase();
    let n0_up = n0.to_ascii_uppercase();
    let end = hay.len() - needle.len();
    let mut i = 0usize;
    while i <= end {
        let b = hay[i];
        if b == n0 || b == n0_lo || b == n0_up {
            let mut ok = true;
            let mut j = 1usize;
            while j < needle.len() {
                if !hay[i + j].eq_ignore_ascii_case(&needle[j]) {
                    ok = false;
                    break;
                }
                j += 1;
            }
            if ok {
                return true;
            }
        }
        i += 1;
    }
    false
}

#[inline]
pub fn contains_cs(hay: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    if needle.len() > hay.len() {
        return false;
    }
    hay.windows(needle.len()).any(|w| w == needle)
}

/// Compare two names case-insensitively (ASCII fold), natural case-insensitive name order.
pub fn cmp_name_ci(a: &[u8], b: &[u8]) -> std::cmp::Ordering {
    let n = a.len().min(b.len());
    for i in 0..n {
        let x = a[i].to_ascii_lowercase();
        let y = b[i].to_ascii_lowercase();
        if x != y {
            return x.cmp(&y);
        }
    }
    a.len().cmp(&b.len())
}

// ---------------------------------------------------------------------------
// Snapshot persistence
// ---------------------------------------------------------------------------

pub fn snapshot_path(cache_dir: &Path, root: &str) -> std::path::PathBuf {
    let safe: String = root
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    cache_dir.join(format!("idx_v4_{}.bin", safe))
}

pub fn save_snapshot(cache_dir: &Path, vi: &VolumeIndex) -> std::io::Result<()> {
    std::fs::create_dir_all(cache_dir)?;
    let snap = vi.to_snapshot();
    write_snapshot(&snapshot_path(cache_dir, &vi.root), &snap)
}

/// Serialize + atomically write an already-cloned snapshot (call without holding the index lock).
pub fn write_snapshot(final_path: &Path, snap: &VolumeSnapshot) -> std::io::Result<()> {
    if let Some(dir) = final_path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let bytes = bincode::serialize(snap).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    let tmp = final_path.with_extension("bin.tmp");
    std::fs::write(&tmp, &bytes)?;
    std::fs::rename(&tmp, final_path)?;
    Ok(())
}

pub fn load_snapshot(cache_dir: &Path, root: &str) -> Option<VolumeIndex> {
    let p = snapshot_path(cache_dir, root);
    let bytes = std::fs::read(&p).ok()?;
    let snap: VolumeSnapshot = bincode::deserialize(&bytes).ok()?;
    Some(VolumeIndex::from_snapshot(snap))
}
