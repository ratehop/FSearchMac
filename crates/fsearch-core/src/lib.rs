pub mod apfs;
pub mod ntfs;
pub mod query;
pub mod store;
pub mod watcher;

use query::{Query, Row, SearchResult, SortBy};
use std::collections::{HashSet, VecDeque};
use std::os::unix::fs::MetadataExt;
use std::sync::Mutex;
use std::path::{Path, PathBuf};
use std::time::Instant;
use store::*;

pub struct Index {
    pub volumes: Vec<VolumeIndex>,
    pub cache_dir: PathBuf,
    pub dirty: bool,
    pub change_seq: u64,
}

impl Index {
    pub fn new(cache_dir: PathBuf) -> Self {
        Index { volumes: Vec::new(), cache_dir, dirty: false, change_seq: 0 }
    }

    pub fn total_objects(&self) -> usize {
        self.volumes.iter().map(|v| v.alive_count).sum()
    }

    pub fn searching(&self) -> bool {
        self.volumes.iter().any(|v| v.scanning)
    }

    pub fn save_all(&mut self) {
        for v in &self.volumes {
            if !v.scanning {
                let _ = save_snapshot(&self.cache_dir, v);
            }
        }
        self.dirty = false;
    }

    /// Clone the snapshots of all finished volumes (in-memory only, fast) so the caller
    /// can serialize and write them to disk *without* holding the index lock.
    pub fn take_snapshots(&mut self) -> Vec<(PathBuf, VolumeSnapshot)> {
        let mut out = Vec::new();
        for v in &self.volumes {
            if !v.scanning {
                out.push((snapshot_path(&self.cache_dir, &v.root), v.to_snapshot()));
            }
        }
        self.dirty = false;
        out
    }

    pub fn search(&self, q: &str, sort: SortBy, desc: bool, offset: usize, limit: usize, clean: bool) -> SearchResult {
        self.search_scoped(q, sort, desc, offset, limit, clean, None)
    }

    /// Like `search`, but `only = Some(root)` restricts evaluation to the volume mounted at `root`
    /// (needed for the internal disk "/" whose path prefix matches every volume).
    pub fn search_scoped(
        &self,
        q: &str,
        sort: SortBy,
        desc: bool,
        offset: usize,
        limit: usize,
        clean: bool,
        only: Option<&str>,
    ) -> SearchResult {
        let t = Instant::now();
        let query = Query::parse(q);
        let mut matches: Vec<(u16, u32)> = Vec::new();
        for (vi_idx, vi) in self.volumes.iter().enumerate() {
            if let Some(r) = only {
                if vi.root != r {
                    continue;
                }
            }
            let ids = query.eval_volume(vi, clean);
            matches.extend(ids.into_iter().map(|id| (vi_idx as u16, id)));
        }
        let vol = |v: u16| -> &VolumeIndex { &self.volumes[v as usize] };
        match sort {
            SortBy::Name => matches.sort_by(|a, b| {
                cmp_name_ci(vol(a.0).name_bytes(a.1), vol(b.0).name_bytes(b.1))
            }),
            SortBy::Path => {
                let mut keyed: Vec<(String, u16, u32)> = matches
                    .iter()
                    .map(|&(v, id)| (vol(v).path_of(id), v, id))
                    .collect();
                keyed.sort_by(|a, b| cmp_name_ci(a.0.as_bytes(), b.0.as_bytes()));
                matches = keyed.into_iter().map(|(_, v, id)| (v, id)).collect();
            }
            SortBy::Size => matches.sort_by(|a, b| {
                let (ea, eb) = (&vol(a.0).entries[a.1 as usize], &vol(b.0).entries[b.1 as usize]);
                ea.size.cmp(&eb.size).then_with(|| {
                    cmp_name_ci(vol(a.0).name_bytes(a.1), vol(b.0).name_bytes(b.1))
                })
            }),
            SortBy::Mtime => matches.sort_by(|a, b| {
                let (ea, eb) = (&vol(a.0).entries[a.1 as usize], &vol(b.0).entries[b.1 as usize]);
                ea.mtime.cmp(&eb.mtime).then_with(|| {
                    cmp_name_ci(vol(a.0).name_bytes(a.1), vol(b.0).name_bytes(b.1))
                })
            }),
            SortBy::Ext => matches.sort_by(|a, b| {
                let na = ext_of(vol(a.0).name(a.1));
                let nb = ext_of(vol(b.0).name(b.1));
                na.as_str().cmp(nb.as_str()).then_with(|| {
                    cmp_name_ci(vol(a.0).name_bytes(a.1), vol(b.0).name_bytes(b.1))
                })
            }),
        }
        if desc {
            matches.reverse();
        }
        let total = matches.len();
        let rows: Vec<Row> = matches
            .iter()
            .skip(offset)
            .take(limit)
            .map(|&(v, id)| {
                let vi = vol(v);
                let e = &vi.entries[id as usize];
                Row {
                    id: ((v as u64) << 32) | id as u64,
                    name: vi.name(id).to_string(),
                    path: vi.path_of(id),
                    size: if e.is_dir() { 0 } else { e.size },
                    mtime: e.mtime,
                    is_dir: e.is_dir(),
                }
            })
            .collect();
        SearchResult { total, elapsed_ms: (t.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0, rows }
    }
}

fn ext_of(name: &str) -> String {
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => name[i + 1..].to_ascii_lowercase(),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------------------
// Incremental filesystem sync used by the FSEvents watcher
// ---------------------------------------------------------------------------

#[inline]
pub fn is_noise_name(name: &str) -> bool {
    name.starts_with("._")
        || matches!(
            name,
            ".fseventsd" | ".Spotlight-V100" | ".Trashes" | ".TemporaryItems" | ".DocumentRevisions-V100"
        )
}

fn meta_of(m: &std::fs::Metadata) -> (bool, u64, i64) {
    (m.is_dir(), m.len(), m.mtime())
}

/// Synchronise a single path (file or directory subtree) with the real filesystem.
/// `deep` = also recurse into existing subdirectories.
pub fn sync_subtree(vi: &mut VolumeIndex, path: &str, deep: bool) {
    if path == vi.root || path.trim_end_matches('/').is_empty() {
        // never remove the root itself
        sync_dir_children(vi, path, vi.root_id, deep);
        return;
    }
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(_) => {
            vi.remove_path(path);
            return;
        }
    };
    let (is_dir, size, mtime) = meta_of(&meta);
    match vi.upsert_meta(path, is_dir, size, mtime) {
        Some((id, created)) => {
            let base = path.rsplit('/').next().unwrap_or("");
            let junk = is_junk_path(path, base, is_dir, size);
            let e = &mut vi.entries[id as usize];
            e.flags = (e.flags & !F_JUNK) | if junk { F_JUNK } else { 0 };
            if is_dir {
                sync_dir_children(vi, path, id, deep || created);
            }
        }
        None => {}
    }
}

pub fn sync_dir_children(vi: &mut VolumeIndex, dir_path: &str, dir_id: u32, deep: bool) {
    let rd = match std::fs::read_dir(dir_path) {
        Ok(r) => r,
        Err(_) => return,
    };
    let mut actual: Vec<(String, bool, u64, i64)> = Vec::new();
    for ent in rd.flatten() {
        let name = ent.file_name().to_string_lossy().into_owned();
        if is_noise_name(&name) {
            continue;
        }
        let meta = match ent.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let (is_dir, size, mtime) = meta_of(&meta);
        actual.push((name, is_dir, size, mtime));
    }
    // remove indexed children that vanished
    let existing: Vec<u32> = vi.children.get(&dir_id).cloned().unwrap_or_default();
    for cid in existing {
        if !vi.entries[cid as usize].is_alive() {
            continue;
        }
        let cname = vi.name(cid).to_string();
        if !actual.iter().any(|(n, _, _, _)| *n == cname) {
            let n = vi.remove_subtree(cid);
            if n > 0 {
                vi.detach(cid);
            }
        }
    }
    // upsert actual entries
    for (name, is_dir, size, mtime) in actual {
        let child_path = if dir_path == "/" {
            format!("/{}", name)
        } else {
            format!("{}/{}", dir_path.trim_end_matches('/'), name)
        };
        let junk = is_junk_path(&child_path, &name, is_dir, size);
        match vi.find_child(dir_id, &name) {
            Some(id) => {
                {
                    let e = &mut vi.entries[id as usize];
                    e.size = size;
                    e.mtime = mtime;
                    if is_dir {
                        e.flags |= F_DIR;
                    }
                    e.flags = (e.flags & !F_JUNK) | if junk { F_JUNK } else { 0 };
                }
                if is_dir && deep {
                    sync_dir_children(vi, &child_path, id, true);
                }
            }
            None => {
                let flags = F_ALIVE | if is_dir { F_DIR } else { 0 } | if junk { F_JUNK } else { 0 };
                let id = vi.insert_entry(dir_id, &name, flags, size, mtime);
                if is_dir {
                    sync_dir_children(vi, &child_path, id, true);
                }
            }
        }
    }
}

pub fn parent_path(path: &str) -> Option<String> {
    let p = path.trim_end_matches('/');
    if p.is_empty() {
        return None;
    }
    match p.rfind('/') {
        Some(0) => Some("/".to_string()),
        Some(i) => Some(p[..i].to_string()),
        None => None,
    }
}

/// Apply a batch of FSEvents to the index.
pub fn apply_events(index: &mut Index, vol_idx: usize, events: &[(String, u32, u64)], skip: &[String]) {
    if vol_idx >= index.volumes.len() {
        return;
    }
    let root = index.volumes[vol_idx].root.clone();
    let mut changed = false;
    // "structural" = the set of entries changed (file/folder added, removed or renamed).
    // Pure content/metadata changes (log appends, cache rewrites, ...) only mark the
    // snapshot dirty and must NOT make the UI re-run searches -> no list flicker.
    let mut structural = false;
    for (path, flags, id) in events {
        if *id > index.volumes[vol_idx].last_event_id {
            index.volumes[vol_idx].last_event_id = *id;
        }
        if *flags & 0x10 != 0 {
            continue; // HistoryDone
        }
        if *flags & (0x40 | 0x80) != 0 && path.as_str() != root.as_str() {
            // mount/unmount of nested volume; ignore
            continue;
        }
        if !(path == &root || (path.starts_with(&root) && (root == "/" || path.as_bytes().get(root.len()) == Some(&b'/')))) {
            continue;
        }
        if apfs::should_skip(path, skip) {
            continue;
        }
        if let Some(base) = path.rsplit('/').next() {
            if is_noise_name(base) {
                continue;
            }
        }
        let vi = &mut index.volumes[vol_idx];
        let dropped = *flags & (0x1 | 0x2 | 0x4 | 0x8 | 0x20) != 0; // MustScanSubDirs / drops / RootChanged
        if dropped {
            let deep = *flags & 0x1 != 0;
            let before = vi.alive_count;
            sync_subtree(vi, path, deep);
            if vi.alive_count != before {
                structural = true;
            }
            changed = true;
            continue;
        }
        if *flags & (0x200 | 0x800) != 0 {
            // ItemRemoved | ItemRenamed: the reported path may be the old name.
            if std::fs::symlink_metadata(path).is_err() {
                if vi.remove_path(path) > 0 {
                    structural = true;
                }
            } else {
                let before = vi.alive_count;
                sync_subtree(vi, path, false);
                if vi.alive_count != before {
                    structural = true;
                }
            }
            if let Some(pp) = parent_path(path) {
                let before = vi.alive_count;
                sync_subtree(vi, &pp, false);
                if vi.alive_count != before {
                    structural = true;
                }
            }
            // A rename shows up as Removed(old) + Created(new); the new name lands via
            // the parent rescan above, so treat any successful rename as structural.
            if *flags & 0x800 != 0 && std::fs::symlink_metadata(path).is_ok() {
                structural = true;
            }
            changed = true;
            continue;
        }
        if *flags & (0x100 | 0x400 | 0x1000 | 0x2000 | 0x4000 | 0x8000) != 0 {
            // Created / meta modified / renamed-into / content modified / xattr
            let is_dir_hint = *flags & 0x20000 != 0;
            if std::fs::symlink_metadata(path).is_err() {
                if vi.remove_path(path) > 0 {
                    structural = true;
                }
            } else {
                let before = vi.alive_count;
                sync_subtree(vi, path, is_dir_hint);
                if vi.alive_count != before {
                    structural = true;
                }
            }
            changed = true;
        }
    }
    if changed {
        index.dirty = true;
        if structural {
            index.change_seq = index.change_seq.wrapping_add(1);
        }
    }
}

pub fn cache_dir_default() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    Path::new(&home).join("Library/Application Support/FSearchMac")
}


// ---------------------------------------------------------------------------
// Watcher-driven sync (runs on a dedicated worker thread).
//
// The index lock is ONLY held for short in-memory mutations; every stat /
// read_dir happens outside the lock. A slow volume (macFUSE/NTFS), a huge
// replay of FSEvents history or a pending TCC permission prompt can therefore
// never block the UI thread (search / status keep answering).
// ---------------------------------------------------------------------------

fn within_root(path: &str, root: &str) -> bool {
    path == root
        || (path.starts_with(root) && (root == "/" || path.as_bytes().get(root.len()) == Some(&b'/')))
}

fn path_depth(path: &str) -> usize {
    path.split('/').filter(|s| !s.is_empty()).count()
}

fn is_bundle_path(path: &str) -> bool {
    const BUNDLE_MARKERS: &[&str] = &[
        ".app/", ".framework/", ".bundle/", ".plugin/", ".kext/", ".xpc/", ".appex/", ".prefpane/",
        ".lproj/", ".photoslibrary/", ".fcpbundle/", ".logicx/", ".band/", ".xcarchive/", ".sparsebundle/",
    ];
    BUNDLE_MARKERS.iter().any(|m| path.contains(m))
}

/// Whether a recursive sync may descend into this directory.
fn should_descend(path: &str, name: &str, skip: &[String]) -> bool {
    if name.starts_with('.') || name == "node_modules" {
        return false;
    }
    if is_bundle_path(path) {
        return false;
    }
    if apfs::should_skip(path, skip) {
        return false;
    }
    true
}

fn vol_pos(index: &Index, root: &str) -> Option<usize> {
    index.volumes.iter().position(|v| v.root == root)
}

fn remove_index_path(index: &Mutex<Index>, root: &str, path: &str) -> bool {
    if let Ok(mut guard) = index.lock() {
        if let Some(pos) = vol_pos(&guard, root) {
            return guard.volumes[pos].remove_path(path) > 0;
        }
    }
    false
}

/// Apply a batch of FSEvents without ever holding the lock across filesystem I/O.
/// `root` identifies the volume, so hot-plugged / ejected volumes can be added to or
/// removed from `Index.volumes` without invalidating a running watcher.
pub fn apply_events_async(
    index: &Mutex<Index>,
    root: &str,
    events: &[(String, u32, u64)],
    skip: &[String],
) {
    if events.is_empty() {
        return;
    }
    {
        let mut guard = match index.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let pos = match vol_pos(&guard, root) {
            Some(p) => p,
            None => return, // volume was ejected
        };
        let maxid = events.iter().map(|e| e.2).max().unwrap_or(0);
        if maxid > guard.volumes[pos].last_event_id {
            guard.volumes[pos].last_event_id = maxid;
        }
    }

    let mut queue: VecDeque<(String, bool)> = VecDeque::new();
    let mut structural = false;
    let mut changed = false;

    for (path, flags, _id) in events {
        if *flags & 0x10 != 0 {
            continue; // HistoryDone
        }
        if *flags & (0x40 | 0x80) != 0 && path.as_str() != root {
            continue; // nested mount / unmount
        }
        if !within_root(path, root) {
            continue;
        }
        if apfs::should_skip(path, skip) {
            continue;
        }
        if let Some(base) = path.rsplit('/').next() {
            if is_noise_name(base) {
                continue;
            }
        }
        let dropped = *flags & (0x1 | 0x2 | 0x4 | 0x8 | 0x20) != 0; // MustScanSubDirs / drops / RootChanged
        if dropped {
            // Deep walk only for real sub-trees; never for the volume root or a top-level
            // directory (that would walk the whole disk).
            let deep = *flags & 0x1 != 0 && path.as_str() != root && path_depth(path) >= 3;
            queue.push_back((path.clone(), deep));
            changed = true;
            continue;
        }
        if *flags & (0x200 | 0x800) != 0 {
            // ItemRemoved | ItemRenamed
            let still_there = std::fs::symlink_metadata(path).is_ok();
            if !still_there {
                if remove_index_path(index, root, path) {
                    structural = true;
                }
            } else {
                queue.push_back((path.clone(), false));
            }
            if let Some(pp) = parent_path(path) {
                queue.push_back((pp, false));
            }
            if *flags & 0x800 != 0 && still_there {
                structural = true;
            }
            changed = true;
            continue;
        }
        if *flags & (0x100 | 0x400 | 0x1000 | 0x2000 | 0x4000 | 0x8000) != 0 {
            // Created / meta modified / renamed-into / content modified / xattr
            if std::fs::symlink_metadata(path).is_err() {
                if remove_index_path(index, root, path) {
                    structural = true;
                }
            } else {
                queue.push_back((path.clone(), false));
            }
            changed = true;
        }
    }

    let mut visited: HashSet<String> = HashSet::new();
    // Hard cap on directories touched per batch: protects against a huge replay of
    // FSEvents history after the app was closed for a long time.
    let mut budget: usize = 4096;
    while let Some((path, deep)) = queue.pop_front() {
        if budget == 0 {
            break;
        }
        if !visited.insert(path.clone()) {
            continue;
        }
        budget -= 1;
        sync_one(index, root, &path, deep, skip, &mut queue, &mut structural);
    }

    if changed || structural {
        if let Ok(mut guard) = index.lock() {
            if vol_pos(&guard, root).is_some() {
                guard.dirty = true;
                if structural {
                    guard.change_seq = guard.change_seq.wrapping_add(1);
                }
            }
        }
    }
}

/// Bring one path in sync with the filesystem: stat and list outside the lock, merge inside.
fn sync_one(
    index: &Mutex<Index>,
    root: &str,
    path: &str,
    deep: bool,
    skip: &[String],
    queue: &mut VecDeque<(String, bool)>,
    structural: &mut bool,
) {
    // ---- Phase 1: stat outside the lock ----
    let meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(_) => {
            if remove_index_path(index, root, path) {
                *structural = true;
            }
            return;
        }
    };
    let (is_dir, size, mtime) = meta_of(&meta);

    // ---- Phase 2: upsert the entry, snapshot existing children (lock held briefly) ----
    let (dir_id, existing, created): (Option<u32>, Vec<(u32, String)>, bool) = {
        let mut guard = match index.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let pos = match vol_pos(&guard, root) {
            Some(p) => p,
            None => return,
        };
        let vi = &mut guard.volumes[pos];
        let before = vi.alive_count;
        let mut id_opt: Option<u32> = None;
        let mut created = false;
        if path == vi.root || path.trim_end_matches('/').is_empty() {
            id_opt = Some(vi.root_id);
        } else if let Some(base) = path.rsplit('/').next() {
            if let Some((id, is_new)) = vi.upsert_meta(path, is_dir, size, mtime) {
                created = is_new;
                let junk = is_junk_path(path, base, is_dir, size);
                let e = &mut vi.entries[id as usize];
                e.flags = (e.flags & !F_JUNK) | if junk { F_JUNK } else { 0 };
                id_opt = Some(id);
            }
        }
        if vi.alive_count != before {
            *structural = true;
        }
        if !is_dir {
            (None, Vec::new(), created)
        } else {
            let id = match id_opt {
                Some(i) => i,
                None => return,
            };
            let kids: Vec<(u32, String)> = vi
                .children
                .get(&id)
                .map(|v| {
                    v.iter()
                        .filter(|c| vi.entries[**c as usize].is_alive())
                        .map(|c| (*c, vi.name(*c).to_string()))
                        .collect()
                })
                .unwrap_or_default();
            (Some(id), kids, created)
        }
    };
    let dir_id = match dir_id {
        Some(d) => d,
        None => return,
    };
    let descend = deep || created;

    // ---- Phase 3: read the directory outside the lock ----
    let mut actual: Vec<(String, bool, u64, i64)> = Vec::new();
    match std::fs::read_dir(path) {
        Ok(rd) => {
            for ent in rd.flatten() {
                let name = ent.file_name().to_string_lossy().into_owned();
                if is_noise_name(&name) {
                    continue;
                }
                let meta = match ent.metadata() {
                    Ok(m) => m,
                    Err(_) => continue,
                };
                let (d, sz, mt) = meta_of(&meta);
                actual.push((name, d, sz, mt));
            }
        }
        Err(_) => return, // unreadable (permissions / TCC pending): keep what we had
    }

    // ---- Phase 4: merge the diff in memory (lock held briefly) ----
    let mut guard = match index.lock() {
        Ok(g) => g,
        Err(_) => return,
    };
    let pos = match vol_pos(&guard, root) {
        Some(p) => p,
        None => return,
    };
    let vi = &mut guard.volumes[pos];
    let before = vi.alive_count;
    for (cid, cname) in &existing {
        if !actual.iter().any(|(n, _, _, _)| n == cname) {
            if vi.entries[*cid as usize].is_alive() {
                let n = vi.remove_subtree(*cid);
                if n > 0 {
                    vi.detach(*cid);
                }
            }
        }
    }
    for (name, is_dir, size, mtime) in &actual {
        let child_path = if path == "/" {
            format!("/{}", name)
        } else {
            format!("{}/{}", path.trim_end_matches('/'), name)
        };
        let junk = is_junk_path(&child_path, name, *is_dir, *size);
        match vi.find_child(dir_id, name) {
            Some(id) => {
                {
                    let e = &mut vi.entries[id as usize];
                    e.size = *size;
                    e.mtime = *mtime;
                    if *is_dir {
                        e.flags |= F_DIR;
                    }
                    e.flags = (e.flags & !F_JUNK) | if junk { F_JUNK } else { 0 };
                }
                if *is_dir && descend && should_descend(&child_path, name, skip) {
                    queue.push_back((child_path.clone(), true));
                }
            }
            None => {
                let flags = F_ALIVE | if *is_dir { F_DIR } else { 0 } | if junk { F_JUNK } else { 0 };
                let id = vi.insert_entry(dir_id, name, flags, *size, *mtime);
                let _ = id;
                // A directory that was just created / moved in must be listed recursively.
                if *is_dir && should_descend(&child_path, name, skip) {
                    queue.push_back((child_path.clone(), true));
                }
            }
        }
    }
    if vi.alive_count != before {
        *structural = true;
    }
}
