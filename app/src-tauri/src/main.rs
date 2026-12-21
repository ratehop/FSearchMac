#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use fsearch_core::apfs;
use fsearch_core::query::SortBy;
use fsearch_core::store::{VolKind, VolumeIndex};
use fsearch_core::{cache_dir_default, ntfs, watcher, Index};
use serde::Serialize;
use std::io::Write;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use tauri::{Manager, State};

#[derive(Clone, Default)]
struct ScanProg {
    done: u64,
    total: u64,
    count: usize,
    started: Option<std::time::Instant>,
}

struct AppState {
    index: Arc<Mutex<Index>>,
    prog: Arc<Mutex<HashMap<String, ScanProg>>>,
    /// roots of volumes that appeared while the app was running (hot-plugged):
    /// indexed in the background, without the blocking startup modal
    bg_vols: Arc<Mutex<HashSet<String>>>,
    ql: Arc<Mutex<Option<std::process::Child>>>,
    ql_gen: Arc<std::sync::atomic::AtomicU64>,
}

static QL_HELPER_BIN: &[u8] = include_bytes!("../resources/QLHelper.app/Contents/MacOS/qlhelper");
static QL_HELPER_PLIST: &[u8] = include_bytes!("../resources/QLHelper.app/Contents/Info.plist");

/// Materialise the embedded Quick Look helper app into the cache directory.
fn ensure_ql_helper() -> std::io::Result<std::path::PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let contents = fsearch_core::cache_dir_default().join("QLHelper.app/Contents");
    let exe_dir = contents.join("MacOS");
    std::fs::create_dir_all(&exe_dir)?;
    let exe = exe_dir.join("qlhelper");
    let need = match std::fs::metadata(&exe) {
        Ok(m) => m.len() != QL_HELPER_BIN.len() as u64,
        Err(_) => true,
    };
    if need {
        std::fs::write(&exe, QL_HELPER_BIN)?;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755))?;
    }
    let plist = contents.join("Info.plist");
    if !plist.exists() {
        std::fs::write(&plist, QL_HELPER_PLIST)?;
    }
    Ok(exe)
}

fn terminate_child(child: &mut std::process::Child) {
    unsafe {
        libc::kill(child.id() as i32, libc::SIGTERM);
    }
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if start.elapsed().as_millis() > 400 {
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
            Err(_) => break,
        }
    }
}

#[derive(Serialize)]
struct VolStatus {
    root: String,
    kind: String,
    count: usize,
    scanning: bool,
    /// 0..1 while scanning (index being built), 1 otherwise
    progress: f64,
    /// estimated seconds remaining while scanning, -1 when unknown
    eta_secs: f64,
    elapsed_secs: f64,
    /// entries discovered so far during a scan
    scanned: usize,
    /// NTFS mounted without $MFT (e.g. read-only system driver, Nigate not active):
    /// only a slow directory walk is possible
    slow_ntfs: bool,
    /// true for a volume that was hot-plugged while the app was running
    bg: bool,
}

#[derive(Serialize)]
struct Status {
    scanning: bool,
    total: usize,
    change_seq: u64,
    volumes: Vec<VolStatus>,
}

#[tauri::command]
fn status(state: State<'_, AppState>) -> Status {
    let idx = state.index.lock().unwrap();
    let prog = state.prog.lock().unwrap();
    let bg_vols = state.bg_vols.lock().unwrap();
    Status {
        scanning: idx.volumes.iter().any(|v| v.scanning),
        total: idx.total_objects(),
        change_seq: idx.change_seq,
        volumes: idx
            .volumes
            .iter()
            .map(|v| {
                let p = prog.get(&v.root).cloned().unwrap_or_default();
                let frac = if v.scanning && p.total > 0 {
                    (p.done as f64 / p.total as f64).clamp(0.0, 0.99)
                } else if v.scanning {
                    -1.0 // total unknown: UI shows an indeterminate bar + scanned count
                } else {
                    1.0
                };
                let elapsed = p.started.map(|t| t.elapsed().as_secs_f64()).unwrap_or(0.0);
                let eta = if v.scanning && frac > 0.03 {
                    elapsed * (1.0 - frac) / frac
                } else {
                    -1.0
                };
                VolStatus {
                    root: v.root.clone(),
                    kind: if v.kind == VolKind::Ntfs { "NTFS".into() } else { "APFS".into() },
                    count: v.alive_count,
                    scanning: v.scanning,
                    progress: frac,
                    eta_secs: eta,
                    elapsed_secs: elapsed,
                    scanned: if v.kind == VolKind::Ntfs && p.total > 0 { p.count } else { p.done as usize },
                    slow_ntfs: v.scanning && v.kind == VolKind::Ntfs && p.total == 0,
                    bg: bg_vols.contains(&v.root),
                }
            })
            .collect(),
    }
}

/// Classic category filters (the funnel button at the right of the search box).
fn filter_query(filter: &str) -> Option<&'static str> {
    Some(match filter {
        "video" => "ext:mp4;mkv;avi;mov;wmv;flv;webm;m4v;mpg;mpeg;ts;m2ts;rmvb;rm;3gp;vob;ogv;mts;asf;f4v",
        "audio" => "ext:mp3;wav;flac;aac;ogg;m4a;wma;ape;opus;aiff;alac;mid;midi;amr",
        "image" => "ext:jpg;jpeg;png;gif;bmp;webp;tiff;tif;svg;ico;heic;heif;raw;cr2;nef;arw;dng;psd",
        "doc" => "ext:doc;docx;xls;xlsx;ppt;pptx;pdf;txt;md;rtf;csv;odt;ods;odp;epub;wps;et;dps;pages;numbers;key",
        "archive" => "ext:zip;rar;7z;tar;gz;bz2;xz;iso;cab;tgz;zst",
        "program" => "ext:exe;msi;bat;cmd;com;scr;app;dmg;pkg;sh",
        "folder" => "type:folder",
        _ => return None,
    })
}

#[tauri::command]
async fn search(
    state: State<'_, AppState>,
    query: String,
    sort: String,
    desc: bool,
    offset: usize,
    limit: usize,
    filter: Option<String>,
    clean: Option<bool>,
    volume: Option<String>,
) -> Result<fsearch_core::query::SearchResult, String> {
    let idx = state.index.clone();
    let effective_query = match filter.as_deref().and_then(filter_query) {
        Some(f) if query.trim().is_empty() => f.to_string(),
        Some(f) => format!("{} {}", query.trim(), f),
        None => query,
    };
    tauri::async_runtime::spawn_blocking(move || {
        let sort_by = match sort.as_str() {
            "path" => SortBy::Path,
            "size" => SortBy::Size,
            "mtime" => SortBy::Mtime,
            "ext" => SortBy::Ext,
            _ => SortBy::Name,
        };
        let guard = idx.lock().map_err(|_| "index lock poisoned".to_string())?;
        Ok(guard.search_scoped(
            &effective_query,
            sort_by,
            desc,
            offset,
            limit,
            clean.unwrap_or(true),
            volume.as_deref(),
        ))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn open_path(path: String) -> Result<(), String> {
    std::process::Command::new("open")
        .arg(&path)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn reveal_path(path: String) -> Result<(), String> {
    std::process::Command::new("open")
        .arg("-R")
        .arg(&path)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn copy_text(text: String) -> Result<(), String> {
    let mut child = std::process::Command::new("pbcopy")
        .stdin(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    }
    let _ = child.wait();
    Ok(())
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    app.exit(0);
}

/// Finder-style Quick Look (spacebar preview). Spawns our native QLPreviewPanel helper
/// (same panel Finder uses) so every format macOS can preview works, including video.
#[tauri::command]
fn quick_look(app: tauri::AppHandle, state: State<'_, AppState>, path: String) -> Result<(), String> {
    use std::sync::atomic::Ordering;
    use tauri::Emitter;
    {
        let mut guard = state.ql.lock().unwrap();
        if let Some(mut c) = guard.take() {
            terminate_child(&mut c);
        }
    }
    let my_gen = state.ql_gen.fetch_add(1, Ordering::SeqCst) + 1;
    if !std::path::Path::new(&path).exists() {
        return Err(format!("not found: {}", path));
    }
    let exe = ensure_ql_helper().map_err(|e| e.to_string())?;
    let mut child = std::process::Command::new(&exe)
        .arg(&path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    if let Some(stdout) = child.stdout.take() {
        let app2 = app.clone();
        std::thread::spawn(move || {
            use std::io::BufRead;
            let reader = std::io::BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                let l = line.trim().to_string();
                if l == "next" || l == "prev" {
                    let _ = app2.emit("ql-nav", l);
                }
            }
        });
    }
    *state.ql.lock().unwrap() = Some(child);
    let ql = state.ql.clone();
    let gen_counter = state.ql_gen.clone();
    let app3 = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(120));
        let mut guard = ql.lock().unwrap();
        match guard.as_mut() {
            Some(c) => match c.try_wait() {
                Ok(Some(_)) => {
                    *guard = None;
                    let cur = gen_counter.load(Ordering::SeqCst);
                    drop(guard);
                    if cur == my_gen {
                        let _ = app3.emit("ql-closed", ());
                    }
                    break;
                }
                Ok(None) => {}
                Err(_) => {
                    *guard = None;
                    break;
                }
            },
            None => break,
        }
    });
    Ok(())
}

#[tauri::command]
fn close_quick_look(state: State<'_, AppState>) {
    state.ql_gen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let mut guard = state.ql.lock().unwrap();
    if let Some(mut c) = guard.take() {
        terminate_child(&mut c);
    }
}

fn skip_for(root: &str) -> Vec<String> {
    if root == "/" {
        let mut v = apfs::default_skip_prefixes();
        // never react to our own snapshot writes
        v.push(fsearch_core::cache_dir_default().to_string_lossy().to_string());
        // high-churn system/user directories: indexed neither by scan nor by watcher,
        // otherwise the watcher sees non-stop activity and the UI would keep refreshing
        for p in [
            "/private/var/folders",
            "/private/var/log",
            "/private/var/db",
            "/private/var/tmp",
            "/private/tmp",
            "/Library/Logs",
            "/Library/Caches",
        ] {
            v.push(p.to_string());
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.is_empty() {
                // ~/Library is app data, caches and TCC-protected stores (Mail, Messages,
                // Safari, ...): indexing it only produces junk and blocking permission prompts.
                // iCloud Drive (~/Library/Mobile Documents) is exempted in apfs::should_skip.
                for p in ["Library", ".npm", ".cache", ".Trash"] {
                    v.push(format!("{}/{}", home, p));
                }
            }
        }
        v
    } else {
        Vec::new()
    }
}

/// Rough number of entries expected for an APFS volume, used for the scan progress bar.
fn apfs_expected(root: &str, prev: usize) -> u64 {
    if root == "/" {
        1_700_000
    } else if prev > 1000 {
        prev as u64
    } else {
        0 // unknown: the progress bar becomes indeterminate
    }
}

fn kind_label(kind: VolKind) -> String {
    if kind == VolKind::Ntfs {
        "NTFS".into()
    } else {
        "APFS".into()
    }
}

#[derive(Clone, Serialize)]
struct VolReady {
    root: String,
    kind: String,
    count: usize,
    ok: bool,
}

fn start_scan(
    index: Arc<Mutex<Index>>,
    prog: Arc<Mutex<HashMap<String, ScanProg>>>,
    root: String,
    kind: VolKind,
    notify: Option<tauri::AppHandle>,
) {
    let mft_path = format!("{}/$MFT", root.trim_end_matches('/'));
    // Some NTFS drivers (macOS's built-in read-only one) hide $MFT; then fall back to a
    // directory walk (slow, unknown total -> indeterminate progress bar).
    let mft_len: u64 = if kind == VolKind::Ntfs {
        std::fs::metadata(&mft_path).map(|m| m.len()).unwrap_or(0)
    } else {
        0
    };
    let use_mft = kind == VolKind::Ntfs && mft_len > 0;
    let total: u64 = if use_mft {
        mft_len / 1024
    } else if kind == VolKind::Ntfs {
        0
    } else {
        let idx = index.lock().unwrap();
        let prev = idx.volumes.iter().find(|v| v.root == root).map(|v| v.alive_count).unwrap_or(0);
        apfs_expected(&root, prev)
    };
    prog.lock().unwrap().insert(
        root.clone(),
        ScanProg {
            done: 0,
            total,
            count: 0,
            started: Some(std::time::Instant::now()),
        },
    );
    std::thread::spawn(move || {
        let root_cb = root.clone();
        let prog_cb = prog.clone();
        let is_ntfs = use_mft;
        let mut on_prog = move |done: usize| {
            let mut p = prog_cb.lock().unwrap();
            if let Some(e) = p.get_mut(&root_cb) {
                e.done = done as u64;
                if !is_ntfs {
                    e.count = done;
                }
            }
        };
        let vi = if use_mft {
            ntfs::scan_ntfs_mft(&mft_path, &root, |done| on_prog(done))
        } else {
            let skip = skip_for(&root);
            let res = apfs::scan_volume(&root, &skip, |done| on_prog(done));
            res.map(|mut v| {
                if kind == VolKind::Ntfs {
                    v.kind = VolKind::Ntfs;
                }
                v
            })
        };
        match vi {
            Ok(mut vi) => {
                vi.scanning = false;
                let count = vi.alive_count;
                let skip = skip_for(&root);
                let cache_dir = index.lock().unwrap().cache_dir.clone();
                // write the snapshot outside the lock so searches never wait on disk I/O
                let snap_path = fsearch_core::store::snapshot_path(&cache_dir, &root);
                let _ = fsearch_core::store::write_snapshot(&snap_path, &vi.to_snapshot());
                let placed = {
                    let mut idx = index.lock().unwrap();
                    match idx.volumes.iter().position(|v| v.root == root) {
                        Some(pos) => {
                            idx.volumes[pos] = vi;
                            idx.volumes[pos].last_event_id = 0;
                            idx.change_seq += 1;
                            idx.dirty = false;
                            true
                        }
                        None => false, // volume was ejected while scanning
                    }
                };
                prog.lock().unwrap().remove(&root);
                if placed {
                    watcher::start_watcher(index.clone(), &root, 0, skip);
                    if let Some(app) = notify {
                        use tauri::Emitter;
                        let _ = app.emit(
                            "volume-ready",
                            VolReady { root: root.clone(), kind: kind_label(kind), count, ok: true },
                        );
                    }
                }
            }
            Err(e) => {
                eprintln!("[scan] {} failed: {}", root, e);
                {
                    let mut idx = index.lock().unwrap();
                    match idx.volumes.iter().position(|v| v.root == root) {
                        Some(pos) => {
                            if idx.volumes[pos].alive_count == 0 {
                                // nothing usable: drop the volume from the list again
                                idx.volumes.remove(pos);
                                idx.change_seq += 1;
                            } else {
                                idx.volumes[pos].scanning = false;
                            }
                        }
                        None => {}
                    }
                }
                prog.lock().unwrap().remove(&root);
                if let Some(app) = notify {
                    use tauri::Emitter;
                    let _ = app.emit(
                        "volume-ready",
                        VolReady { root: root.clone(), kind: kind_label(kind), count: 0, ok: false },
                    );
                }
            }
        }
    });
}

#[tauri::command]
fn rescan(state: State<'_, AppState>, root: String) -> Result<(), String> {
    let kind = {
        let mut idx = state.index.lock().unwrap();
        let pos = idx.volumes.iter().position(|v| v.root == root);
        match pos {
            Some(i) => {
                if idx.volumes[i].scanning {
                    return Ok(());
                }
                idx.volumes[i].scanning = true;
                idx.volumes[i].kind
            }
            None => return Err("volume not found".into()),
        }
    };
    start_scan(state.index.clone(), state.prog.clone(), root, kind, None);
    Ok(())
}

/// Poll /Volumes while the app is running: hot-plugged disks are added to the index and
/// scanned in the background (without blocking search), ejected ones are removed.
fn start_volume_monitor(
    app: tauri::AppHandle,
    index: Arc<Mutex<Index>>,
    prog: Arc<Mutex<HashMap<String, ScanProg>>>,
    bg_vols: Arc<Mutex<HashSet<String>>>,
) {
    let _ = std::thread::Builder::new()
        .name("fsearch-volumes".into())
        .spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let discovered = discover_volumes();
            let mut added: Vec<(String, VolKind)> = Vec::new();
            let mut removed: Vec<String> = Vec::new();
            {
                let mut idx = match index.lock() {
                    Ok(g) => g,
                    Err(_) => continue,
                };
                let disc_roots: Vec<String> = discovered.iter().map(|(r, _)| r.clone()).collect();
                for (root, kind) in &discovered {
                    if !idx.volumes.iter().any(|v| &v.root == root) {
                        let mut vi = VolumeIndex::new(root, *kind);
                        vi.scanning = true;
                        idx.volumes.push(vi);
                        added.push((root.clone(), *kind));
                    }
                }
                for v in idx.volumes.iter() {
                    if !disc_roots.iter().any(|r| r == &v.root) {
                        removed.push(v.root.clone());
                    }
                }
                if !added.is_empty() || !removed.is_empty() {
                    idx.change_seq = idx.change_seq.wrapping_add(1);
                }
            }
            for root in &removed {
                if let Ok(mut idx) = index.lock() {
                    idx.volumes.retain(|v| &v.root != root);
                }
                prog.lock().unwrap().remove(root);
                bg_vols.lock().unwrap().remove(root);
                println!("[monitor] removed volume {}", root);
            }
            for (root, kind) in added {
                bg_vols.lock().unwrap().insert(root.clone());
                println!("[monitor] hot-plugged volume {} ({:?})", root, kind);
                // Re-plugged disk with an existing snapshot: load it instantly instead of rescanning.
                let loaded = {
                    let cache_dir = index.lock().unwrap().cache_dir.clone();
                    fsearch_core::store::load_snapshot(&cache_dir, &root)
                };
                if let Some(mut vi) = loaded {
                    if vi.kind == kind && vi.alive_count > 0 {
                        vi.scanning = false;
                        let since = vi.last_event_id;
                        let count = vi.alive_count;
                        let placed = {
                            let mut idx = index.lock().unwrap();
                            match idx.volumes.iter().position(|v| v.root == root) {
                                Some(pos) => {
                                    idx.volumes[pos] = vi;
                                    idx.change_seq += 1;
                                    true
                                }
                                None => false,
                            }
                        };
                        if placed {
                            watcher::start_watcher(index.clone(), &root, since, skip_for(&root));
                            use tauri::Emitter;
                            let _ = app.emit(
                                "volume-ready",
                                VolReady { root: root.clone(), kind: kind_label(kind), count, ok: true },
                            );
                            continue;
                        }
                    }
                }
                start_scan(index.clone(), prog.clone(), root, kind, Some(app.clone()));
            }
        });
}

/// Filesystem type name reported by statfs (e.g. "apfs", "ntfs", "exfat").
fn fs_type(path: &std::path::Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut cpath = Vec::with_capacity(path.as_os_str().as_bytes().len() + 1);
    cpath.extend_from_slice(path.as_os_str().as_bytes());
    cpath.push(0);
    unsafe {
        let mut st: libc::statfs = std::mem::zeroed();
        if libc::statfs(cpath.as_ptr() as *const libc::c_char, &mut st) == 0 {
            return std::ffi::CStr::from_ptr(st.f_fstypename.as_ptr())
                .to_string_lossy()
                .into_owned();
        }
    }
    String::new()
}

/// True when the mount point is hidden from the Finder (DMG installers, Recovery, Preboot ...).
fn is_nobrowse(path: &std::path::Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let mut cpath = Vec::with_capacity(path.as_os_str().as_bytes().len() + 1);
    cpath.extend_from_slice(path.as_os_str().as_bytes());
    cpath.push(0);
    unsafe {
        let mut st: libc::statfs = std::mem::zeroed();
        if libc::statfs(cpath.as_ptr() as *const libc::c_char, &mut st) == 0 {
            (st.f_flags as u32) & (libc::MNT_DONTBROWSE as u32) != 0
        } else {
            false
        }
    }
}

fn discover_volumes() -> Vec<(String, VolKind)> {
    let mut vols = vec![("/".to_string(), VolKind::Apfs)];
    if let Ok(rd) = std::fs::read_dir("/Volumes") {
        for ent in rd.flatten() {
            let name = ent.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name == "Macintosh HD" || name == "Recovery" {
                continue;
            }
            let p = ent.path();
            let meta = match std::fs::symlink_metadata(&p) {
                Ok(m) => m,
                Err(_) => continue,
            };
            if !meta.is_dir() {
                continue;
            }
            // mounted disk images (DMG) and other nobrowse volumes are not real disks:
            // skip them so they never show up as a location
            if is_nobrowse(&p) {
                continue;
            }
            let root = p.to_string_lossy().trim_end_matches('/').to_string();
            // NTFS is recognised by filesystem type too: some NTFS mounts (e.g. macOS's
            // built-in read-only driver) hide $MFT, and we must not label them APFS.
            let kind = if fs_type(&p) == "ntfs" || p.join("$MFT").exists() {
                VolKind::Ntfs
            } else {
                VolKind::Apfs
            };
            vols.push((root, kind));
        }
    }
    vols
}


/* ------------------------- native macOS menu bar ------------------------- */

/// The macOS system language: true when the first preferred language is Chinese.
fn system_is_zh() -> bool {
    if let Ok(o) = std::process::Command::new("defaults")
        .args(["read", "-g", "AppleLanguages"])
        .output()
    {
        let s = String::from_utf8_lossy(&o.stdout);
        for line in s.lines() {
            let l = line.trim();
            if l.is_empty() || l == "(" || l == ")" {
                continue;
            }
            let l = l.trim_matches(|c| c == '"' || c == ',' || c == '(' || c == ')' || c == ' ');
            return l.to_lowercase().starts_with("zh");
        }
    }
    let lang = std::env::var("LANG").unwrap_or_default().to_lowercase();
    lang.starts_with("zh")
}

fn build_menu<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    zh: bool,
) -> tauri::Result<tauri::menu::Menu<R>> {
    use tauri::menu::{MenuBuilder, MenuItemBuilder, PredefinedMenuItem, SubmenuBuilder};
    let t = |z: &'static str, e: &'static str| -> &'static str { if zh { z } else { e } };
    let about = MenuItemBuilder::with_id("about", t("关于 FSearch Mac", "About FSearch Mac")).build(app)?;
    let settings = MenuItemBuilder::with_id("settings", t("设置…", "Settings…"))
        .accelerator("CmdOrCtrl+,")
        .build(app)?;
    let services = PredefinedMenuItem::services(app, Some(t("服务", "Services")))?;
    let hide = PredefinedMenuItem::hide(app, Some(t("隐藏 FSearch Mac", "Hide FSearch Mac")))?;
    let hide_others = PredefinedMenuItem::hide_others(app, Some(t("隐藏其他", "Hide Others")))?;
    let show_all = PredefinedMenuItem::show_all(app, Some(t("全部显示", "Show All")))?;
    let quit = PredefinedMenuItem::quit(app, Some(t("退出 FSearch Mac", "Quit FSearch Mac")))?;
    let app_menu = SubmenuBuilder::new(app, "FSearch Mac")
        .item(&about)
        .separator()
        .item(&settings)
        .separator()
        .item(&services)
        .separator()
        .item(&hide)
        .item(&hide_others)
        .item(&show_all)
        .separator()
        .item(&quit)
        .build()?;

    let undo = PredefinedMenuItem::undo(app, Some(t("撤销", "Undo")))?;
    let redo = PredefinedMenuItem::redo(app, Some(t("重做", "Redo")))?;
    let cut = PredefinedMenuItem::cut(app, Some(t("剪切", "Cut")))?;
    let copy = PredefinedMenuItem::copy(app, Some(t("复制", "Copy")))?;
    let paste = PredefinedMenuItem::paste(app, Some(t("粘贴", "Paste")))?;
    let select_all = PredefinedMenuItem::select_all(app, Some(t("全选", "Select All")))?;
    let edit_menu = SubmenuBuilder::new(app, t("编辑", "Edit"))
        .item(&undo)
        .item(&redo)
        .separator()
        .item(&cut)
        .item(&copy)
        .item(&paste)
        .separator()
        .item(&select_all)
        .build()?;

    MenuBuilder::new(app).item(&app_menu).item(&edit_menu).build()
}

/* ------------------------- permissions (Settings) ------------------------- */

#[derive(Serialize)]
struct PermStatus {
    id: String,
    /// true = allowed, false = denied
    ok: bool,
    /// false when the folder does not exist on this Mac
    exists: bool,
}

fn home_path(rel: &str) -> std::path::PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".to_string());
    std::path::PathBuf::from(home).join(rel)
}

/// Some(true) readable, Some(false) denied, None does not exist.
fn probe_dir(p: &std::path::Path) -> Option<bool> {
    match std::fs::read_dir(p) {
        Ok(_) => Some(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => Some(false),
    }
}

/// Full Disk Access: readable protected TCC locations prove the grant.
fn check_fda() -> bool {
    let probes = [
        "Library/Application Support/com.apple.TCC/TCC.db",
        "Library/Safari",
        "Library/Mail",
        "Library/Messages",
        "Library/Cookies",
    ];
    let mut denied = false;
    for rel in probes {
        let p = home_path(rel);
        let r = if p.is_dir() { probe_dir(&p) } else { match std::fs::File::open(&p) { Ok(_) => Some(true), Err(e) if e.kind() == std::io::ErrorKind::NotFound => None, Err(_) => Some(false) } };
        match r {
            Some(true) => return true,
            Some(false) => denied = true,
            None => {}
        }
    }
    !denied
}

fn folder_perm(kind: &str) -> Option<bool> {
    let rel = match kind {
        "desktop" => "Desktop",
        "documents" => "Documents",
        "downloads" => "Downloads",
        _ => return None,
    };
    probe_dir(&home_path(rel))
}

#[tauri::command]
fn check_permissions() -> Vec<PermStatus> {
    let mut out = vec![PermStatus { id: "fda".into(), ok: check_fda(), exists: true }];
    for id in ["desktop", "documents", "downloads"] {
        let r = folder_perm(id);
        out.push(PermStatus {
            id: id.into(),
            ok: r.unwrap_or(true),
            exists: r.is_some(),
        });
    }
    out
}

/// Touching a protected folder makes macOS show its "allow access" prompt.
#[tauri::command]
fn request_folder_access(kind: String) -> Option<bool> {
    let rel = match kind.as_str() {
        "desktop" => "Desktop",
        "documents" => "Documents",
        "downloads" => "Downloads",
        _ => return None,
    };
    let p = home_path(rel);
    let _ = std::fs::read_dir(&p);
    probe_dir(&p)
}

#[tauri::command]
fn open_privacy_settings(kind: String) -> Result<(), String> {
    let url = match kind.as_str() {
        "fda" => "x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles",
        "files" | "desktop" | "documents" | "downloads" => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders"
        }
        _ => "x-apple.systempreferences:com.apple.preference.security",
    };
    std::process::Command::new("open")
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn restart_app(app: tauri::AppHandle) {
    if let Ok(exe) = std::env::current_exe() {
        // .../FSearch Mac.app/Contents/MacOS/fsearch-mac -> the .app bundle
        let bundle = exe.parent().and_then(|p| p.parent()).and_then(|p| p.parent());
        match bundle {
            Some(b) if b.extension().map(|e| e == "app").unwrap_or(false) => {
                let _ = std::process::Command::new("open").arg("-n").arg(b).spawn();
            }
            _ => {
                let _ = std::process::Command::new("open").arg("-n").arg(&exe).spawn();
            }
        }
    }
    app.exit(0);
}

fn main() {
    let cache_dir = cache_dir_default();
    let _ = std::fs::create_dir_all(&cache_dir);
    // drop snapshots from older index formats (v1 had no junk flags) so they get rebuilt
    if let Ok(rd) = std::fs::read_dir(&cache_dir) {
        for ent in rd.flatten() {
            let name = ent.file_name().to_string_lossy().into_owned();
            if name.starts_with("idx_") && !name.starts_with("idx_v4_") {
                let _ = std::fs::remove_file(ent.path());
            }
        }
    }
    let discovered = discover_volumes();
    // remove snapshots of volumes that are gone or no longer eligible (e.g. mounted DMG images)
    {
        let expected: std::collections::HashSet<std::path::PathBuf> = discovered
            .iter()
            .map(|(r, _)| fsearch_core::store::snapshot_path(&cache_dir, r))
            .collect();
        if let Ok(rd) = std::fs::read_dir(&cache_dir) {
            for ent in rd.flatten() {
                let p = ent.path();
                let name = ent.file_name().to_string_lossy().into_owned();
                if name.starts_with("idx_v4_") && !expected.contains(&p) {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
    }
    let index = Arc::new(Mutex::new(Index::new(cache_dir.clone())));
    let prog: Arc<Mutex<HashMap<String, ScanProg>>> = Arc::new(Mutex::new(HashMap::new()));
    let mut to_scan: Vec<(usize, String, VolKind)> = Vec::new();
    let mut watchers: Vec<(usize, String, u64, Vec<String>)> = Vec::new();

    for (root, kind) in discovered {
        let mut idx = index.lock().unwrap();
        let vol_idx = idx.volumes.len();
        match fsearch_core::store::load_snapshot(&cache_dir, &root) {
            Some(mut vi) if vi.kind == kind && vi.alive_count > 0 => {
                vi.scanning = false;
                let since = vi.last_event_id;
                idx.volumes.push(vi);
                watchers.push((vol_idx, root.clone(), since, skip_for(&root)));
                println!("[startup] loaded snapshot {} ({} entries)", root, idx.volumes[vol_idx].alive_count);
            }
            _ => {
                let mut vi = VolumeIndex::new(&root, kind);
                vi.scanning = true;
                idx.volumes.push(vi);
                to_scan.push((vol_idx, root.clone(), kind));
            }
        }
    }
    drop(index.lock().unwrap());

    for (_vol_idx, root, kind) in to_scan {
        start_scan(index.clone(), prog.clone(), root, kind, None);
    }
    for (_vol_idx, root, since, skip) in watchers {
        watcher::start_watcher(index.clone(), &root, since, skip);
    }

    // periodic snapshot saver (throttled: a busy volume dirties the index constantly,
    // so only persist every 60s to avoid rewriting ~170MB of snapshots all the time)
    {
        let index = index.clone();
        std::thread::spawn(move || {
            let mut last_save = std::time::Instant::now();
            loop {
                std::thread::sleep(std::time::Duration::from_secs(5));
                let snaps = {
                    let mut idx = index.lock().unwrap();
                    if idx.dirty && !idx.searching() && last_save.elapsed().as_secs() >= 60 {
                        last_save = std::time::Instant::now();
                        Some(idx.take_snapshots())
                    } else {
                        None
                    }
                };
                if let Some(list) = snaps {
                    // serialization + disk writes happen outside the index lock
                    for (path, snap) in list {
                        let _ = fsearch_core::store::write_snapshot(&path, &snap);
                    }
                }
            }
        });
    }

    let bg_vols: Arc<Mutex<HashSet<String>>> = Arc::new(Mutex::new(HashSet::new()));
    let state = AppState {
        index: index.clone(),
        prog: prog.clone(),
        bg_vols: bg_vols.clone(),
        ql: Arc::new(Mutex::new(None)),
        ql_gen: Arc::new(std::sync::atomic::AtomicU64::new(0)),
    };
    let mon_index = index.clone();
    let mon_prog = prog.clone();
    let mon_bg = bg_vols.clone();

    tauri::Builder::default()
        .manage(state)
        .setup(move |app| {
            let zh = system_is_zh();
            let menu = build_menu(app.handle(), zh)?;
            app.set_menu(menu)?;
            start_volume_monitor(app.handle().clone(), mon_index, mon_prog, mon_bg);
            Ok(())
        })
        .on_menu_event(|app, event| {
            use tauri::Emitter;
            match event.id().as_ref() {
                "about" => {
                    let _ = app.emit("menu-about", ());
                }
                "settings" => {
                    let _ = app.emit("menu-settings", ());
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            status,
            search,
            open_path,
            reveal_path,
            copy_text,
            rescan,
            quit_app,
            quick_look,
            close_quick_look,
            check_permissions,
            request_folder_access,
            open_privacy_settings,
            restart_app
        ])
        .run(tauri::generate_context!())
        .expect("error while running FSearch Mac");
}
