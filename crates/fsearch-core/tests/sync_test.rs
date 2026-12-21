use fsearch_core::query::SortBy;
use fsearch_core::{apfs, apply_events, sync_subtree, Index};
use std::fs;
use std::path::PathBuf;

fn tmp_dir(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("evunit_{}_{}", tag, std::process::id()));
    let _ = fs::remove_dir_all(&p);
    fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn scan_search_and_incremental_sync() {
    let root = tmp_dir("inc");
    let root_s = root.to_string_lossy().to_string();
    fs::write(root.join("a.txt"), b"hello").unwrap();
    fs::create_dir(root.join("sub")).unwrap();
    fs::write(root.join("sub/b.pdf"), b"pdf").unwrap();

    let vi = apfs::scan_volume(&root_s, &[], |_| {}).unwrap();
    assert_eq!(vi.alive_count, 4, "root + a.txt + sub + b.pdf");

    let mut idx = Index::new(std::env::temp_dir());
    idx.volumes.push(vi);

    let r = idx.search("a.txt", SortBy::Name, false, 0, 10, false);
    assert_eq!(r.total, 1);
    assert_eq!(r.rows[0].path, format!("{}/a.txt", root_s));

    let r = idx.search("ext:pdf", SortBy::Name, false, 0, 10, false);
    assert_eq!(r.total, 1);
    assert!(r.rows[0].is_dir == false);
    assert_eq!(r.rows[0].size, 3);

    // --- incremental: create c.osv via sync_subtree
    let c_path = format!("{}/c.osv", root_s);
    fs::write(&c_path, b"osv").unwrap();
    sync_subtree(&mut idx.volumes[0], &c_path, false);
    let r = idx.search(".osv", SortBy::Name, false, 0, 10, false);
    assert_eq!(r.total, 1);
    assert_eq!(r.rows[0].name, "c.osv");
    let r = idx.search("ext:osv", SortBy::Name, false, 0, 10, false);
    assert_eq!(r.total, 1);
    // path-scoped query like dragging the folder into the search box
    let q = format!("path:\"{}\" .osv", root_s);
    let r = idx.search(&q, SortBy::Name, false, 0, 10, false);
    assert_eq!(r.total, 1);

    // --- incremental: rename sub/b.pdf -> sub/b2.pdf through FSEvents-style events
    fs::rename(root.join("sub/b.pdf"), root.join("sub/b2.pdf")).unwrap();
    apply_events(
        &mut idx,
        0,
        &[
            (format!("{}/sub/b.pdf", root_s), 0x800 | 0x200, 100),   // ItemRenamed | ItemRemoved
            (format!("{}/sub/b2.pdf", root_s), 0x100 | 0x10000, 101), // ItemCreated
        ],
        &[],
    );
    let r = idx.search("ext:pdf", SortBy::Name, false, 0, 10, false);
    assert_eq!(r.total, 1);
    assert_eq!(r.rows[0].name, "b2.pdf");

    // --- incremental: delete directory subtree
    fs::remove_dir_all(root.join("sub")).unwrap();
    apply_events(&mut idx, 0, &[(format!("{}/sub", root_s), 0x200 | 0x20000, 102)], &[]);
    let r = idx.search("ext:pdf", SortBy::Name, false, 0, 10, false);
    assert_eq!(r.total, 0);
    assert_eq!(idx.volumes[0].alive_count, 3, "root + a.txt + c.osv");

    // --- AppleDouble noise is filtered by the watcher
    fs::write(root.join("._junk"), b"x").unwrap();
    apply_events(&mut idx, 0, &[(format!("{}/._junk", root_s), 0x100, 103)], &[]);
    assert_eq!(idx.volumes[0].alive_count, 3);

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn query_syntax() {
    let root = tmp_dir("q");
    let root_s = root.to_string_lossy().to_string();
    fs::create_dir(root.join("Reports")).unwrap();
    fs::write(root.join("Reports/2025 Q1 report.pdf"), b"x").unwrap();
    fs::write(root.join("notes.txt"), b"x").unwrap();
    fs::write(root.join("clip.mp4"), b"x").unwrap();

    let vi = apfs::scan_volume(&root_s, &[], |_| {}).unwrap();
    let mut idx = Index::new(std::env::temp_dir());
    idx.volumes.push(vi);

    assert_eq!(idx.search("report pdf", SortBy::Name, false, 0, 10, false).total, 1);
    assert_eq!(idx.search("mp4 | txt", SortBy::Name, false, 0, 10, false).total, 2);
    assert_eq!(idx.search("!ext:mp4 !ext:txt type:file", SortBy::Name, false, 0, 10, false).total, 1);
    assert_eq!(idx.search("*.mp4", SortBy::Name, false, 0, 10, false).total, 1);
    assert_eq!(idx.search("type:folder", SortBy::Name, false, 0, 10, false).total, 1);
    assert_eq!(idx.search("name:\"2025 Q1\"", SortBy::Name, false, 0, 10, false).total, 1);
    assert_eq!(idx.search("path:reports ext:pdf report", SortBy::Name, false, 0, 10, false).total, 1);
    assert_eq!(idx.search("size:>0 ext:pdf", SortBy::Name, false, 0, 10, false).total, 1);
    assert_eq!(idx.search("regex:^clip\\d*\\.mp4$", SortBy::Name, false, 0, 10, false).total, 1);
    // sorting
    let r = idx.search("type:file", SortBy::Size, true, 0, 10, false);
    assert_eq!(r.total, 3);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn clean_filter_hides_junk_keeps_real_files() {
    let root = tmp_dir("clean");
    let root_s = root.to_string_lossy().to_string();
    fs::write(root.join("real.txt"), b"hello world").unwrap();
    fs::write(root.join("empty.txt"), b"").unwrap();
    fs::write(root.join("tiny.png"), vec![0u8; 200]).unwrap();
    fs::write(root.join("big.png"), vec![0u8; 20 * 1024]).unwrap();
    fs::write(root.join(".hidden"), b"secret").unwrap();
    fs::write(root.join("notes.log"), b"log line").unwrap();
    fs::create_dir_all(root.join("Demo.app/Contents/MacOS")).unwrap();
    fs::write(root.join("Demo.app/Contents/MacOS/Demo"), vec![0u8; 32 * 1024]).unwrap();
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::write(root.join("sub/keep.pdf"), b"pdf").unwrap();

    let vi = apfs::scan_volume(&root_s, &[], |_| {}).unwrap();
    let mut idx = Index::new(std::env::temp_dir());
    idx.volumes.push(vi);

    // clean = true: only real user files + the .app bundle + folders remain
    let r = idx.search("", SortBy::Name, false, 0, 100, true);
    let names: Vec<String> = r.rows.iter().map(|x| x.name.clone()).collect();
    assert!(names.contains(&"real.txt".to_string()), "names={:?}", names);
    assert!(names.contains(&"big.png".to_string()));
    assert!(names.contains(&"Demo.app".to_string()));
    assert!(names.contains(&"keep.pdf".to_string()));
    assert!(!names.contains(&"empty.txt".to_string()), "0-byte file should be hidden");
    assert!(!names.contains(&"tiny.png".to_string()), "tiny png should be hidden");
    assert!(!names.contains(&".hidden".to_string()));
    assert!(!names.contains(&"notes.log".to_string()));
    assert!(!names.contains(&"Contents".to_string()), "app internals should be hidden");
    assert!(!names.contains(&"Demo".to_string()), "app binary should be hidden");

    // clean = false: everything is visible again
    let all = idx.search("", SortBy::Name, false, 0, 100, false);
    let all_names: Vec<String> = all.rows.iter().map(|x| x.name.clone()).collect();
    assert!(all_names.contains(&"empty.txt".to_string()));
    assert!(all_names.contains(&"tiny.png".to_string()));
    assert!(all_names.contains(&".hidden".to_string()));
    assert!(all_names.contains(&"Contents".to_string()));

    // incremental create of a tiny png gets flagged as junk too
    let p = format!("{}/new_thumb.png", root_s);
    fs::write(&p, vec![0u8; 100]).unwrap();
    sync_subtree(&mut idx.volumes[0], &p, false);
    let r = idx.search("new_thumb", SortBy::Name, false, 0, 10, true);
    assert_eq!(r.total, 0);
    let r = idx.search("new_thumb", SortBy::Name, false, 0, 10, false);
    assert_eq!(r.total, 1);

    let _ = fs::remove_dir_all(&root);
}
