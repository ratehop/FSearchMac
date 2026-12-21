use fsearch_core::query::SortBy;
use fsearch_core::*;
use std::path::Path;
use std::time::Instant;

fn build_volume(root: &str) -> (store::VolumeIndex, f64) {
    let t = Instant::now();
    let mft = Path::new(root).join("$MFT");
    let vi = if mft.exists() {
        ntfs::scan_ntfs_mft(&mft.to_string_lossy(), root, |n| {
            if n % 500_000 == 0 {
                eprintln!("  indexed {} ...", n);
            }
        })
        .expect("ntfs scan")
    } else {
        let skip = apfs::default_skip_prefixes();
        apfs::scan_volume(root, &skip, |n| {
            if n % 500_000 == 0 {
                eprintln!("  indexed {} ...", n);
            }
        })
        .expect("apfs scan")
    };
    (vi, t.elapsed().as_secs_f64())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: evcli search <root> <query> [sort=name] [limit=20]");
        eprintln!("       evcli bench <root>");
        std::process::exit(1);
    }
    let cmd = args[1].as_str();
    let root = args[2].trim_end_matches('/').to_string();
    let root = if root.is_empty() { "/".to_string() } else { root };
    let (vi, secs) = build_volume(&root);
    eprintln!(
        "[scan] {} entries in {:.2}s ({:?})",
        vi.alive_count, secs, vi.kind
    );
    let mut idx = Index::new(cache_dir_default());
    idx.volumes.push(vi);

    match cmd {
        "search" => {
            let q = args.get(3).map(|s| s.as_str()).unwrap_or("");
            let sort = match args.get(4).map(|s| s.as_str()).unwrap_or("name") {
                "path" => SortBy::Path,
                "size" => SortBy::Size,
                "mtime" => SortBy::Mtime,
                "ext" => SortBy::Ext,
                _ => SortBy::Name,
            };
            let limit: usize = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(20);
            let res = idx.search(q, sort, false, 0, limit, true);
            println!("query={:?} total={} elapsed={}ms", q, res.total, res.elapsed_ms);
            for r in &res.rows {
                println!(
                    "{:>12}  {:>19}  {}  {}",
                    query::format_size(r.size),
                    fmt_time(r.mtime),
                    if r.is_dir { "D" } else { "F" },
                    r.path
                );
            }
        }
        "bench" => {
            let queries = [
                "", "report", "*.pdf", "ext:mp4 size:>1gb", "type:folder", "path:backup", "dm:>=2026-01-01", "!*.tmp",
            ];
            for q in queries {
                let res = idx.search(q, SortBy::Name, false, 0, 5, true);
                println!("q={:?} total={} elapsed={}ms top={:?}", q, res.total, res.elapsed_ms, res.rows.first().map(|r| r.name.clone()));
            }
        }
        _ => eprintln!("unknown command"),
    }
}

fn fmt_time(t: i64) -> String {
    unsafe {
        let tt = t as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&tt, &mut tm);
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min
        )
    }
}
