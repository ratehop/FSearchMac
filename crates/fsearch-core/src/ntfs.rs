//! NTFS $MFT parser: builds a full index from the raw $MFT file exposed by the mount.
use crate::store::*;
use std::fs::File;
use std::io::{BufReader, Read};

const REC: usize = 1024;

#[inline]
fn le16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
#[inline]
fn le32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
#[inline]
fn le64(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes([
        b[o], b[o + 1], b[o + 2], b[o + 3], b[o + 4], b[o + 5], b[o + 6], b[o + 7],
    ])
}

fn ns_rank(ns: u8) -> u8 {
    match ns {
        3 => 3, // Win32 & DOS
        1 => 2, // Win32
        0 => 1, // POSIX
        _ => 0, // DOS-only / unknown
    }
}

struct Raw {
    parent_rec: u32,
    name: String,
    is_dir: bool,
    size: u64,
    mtime: i64,
}

/// FILETIME (100ns since 1601-01-01) -> unix seconds
#[inline]
fn filetime_to_unix(ft: u64) -> i64 {
    (ft / 10_000_000) as i64 - 11_644_473_600
}

fn parse_record(rec: &mut [u8; REC]) -> Option<Raw> {
    let usa_off = le16(rec, 4) as usize;
    let usa_cnt = le16(rec, 6) as usize;
    if usa_cnt >= 1 && usa_off + usa_cnt * 2 <= REC {
        for i in 1..usa_cnt {
            let pos = i * 512 - 2;
            if pos + 2 > REC {
                break;
            }
            rec[pos] = rec[usa_off + i * 2];
            rec[pos + 1] = rec[usa_off + i * 2 + 1];
        }
    }
    let mut off = le16(rec, 0x14) as usize;
    let mut best: Option<(Raw, u8)> = None;
    let mut data_size: Option<u64> = None;
    let mut si_mtime: Option<i64> = None;
    let mut guard = 0;
    while off + 8 <= REC && guard < 64 {
        guard += 1;
        let atype = le32(rec, off);
        if atype == 0xFFFF_FFFF {
            break;
        }
        let alen = le32(rec, off + 4) as usize;
        if alen < 16 || off + alen > REC {
            break;
        }
        let nonres = rec[off + 8] != 0;
        // The $FILE_NAME copy of the size is often stale (hard links, delayed updates);
        // the unnamed $DATA (0x80) attribute is authoritative.
        if atype == 0x80 && data_size.is_none() && rec[off + 9] == 0 {
            if nonres {
                if off + 0x38 <= REC {
                    data_size = Some(le64(rec, off + 0x30));
                }
            } else if off + 0x14 <= REC {
                data_size = Some(le32(rec, off + 0x10) as u64);
            }
        }
        // $STANDARD_INFORMATION (0x10) holds the real timestamps shown by Finder / Explorer.
        // The $FILE_NAME copy is overwritten with the copy time when a file is moved onto NTFS.
        if atype == 0x10 && !nonres && si_mtime.is_none() {
            let vlen = le32(rec, off + 0x10) as usize;
            let voff = le16(rec, off + 0x14) as usize;
            if vlen >= 16 && off + voff + vlen <= REC {
                si_mtime = Some(filetime_to_unix(le64(rec, off + voff + 8)));
            }
        }
        if !nonres && atype == 0x30 {
            let vlen = le32(rec, off + 0x10) as usize;
            let voff = le16(rec, off + 0x14) as usize;
            if vlen >= 66 && off + voff + vlen <= REC {
                let v = &rec[off + voff..off + voff + vlen];
                let parent_ref = le64(v, 0);
                let mtime_ft = le64(v, 16);
                let real_size = le64(v, 48);
                let fflags = le32(v, 56);
                let name_len = v[64] as usize;
                let ns = v[65];
                if name_len > 0 && 66 + name_len * 2 <= v.len() {
                    let units: Vec<u16> = (0..name_len)
                        .map(|i| u16::from_le_bytes([v[66 + i * 2], v[66 + i * 2 + 1]]))
                        .collect();
                    let name = String::from_utf16_lossy(&units);
                    let raw = Raw {
                        parent_rec: (parent_ref & 0x0000_FFFF_FFFF_FFFF) as u32,
                        name,
                        is_dir: fflags & 0x1000_0000 != 0,
                        size: real_size,
                        mtime: filetime_to_unix(mtime_ft),
                    };
                    let better = match &best {
                        None => true,
                        Some((_, bns)) => ns_rank(ns) > ns_rank(*bns),
                    };
                    if better {
                        best = Some((raw, ns));
                    }
                }
            }
        }
        off += alen;
    }
    best.map(|(mut r, _)| {
        if !r.is_dir {
            if let Some(ds) = data_size {
                r.size = ds;
            }
        } else {
            r.size = 0;
        }
        if let Some(si) = si_mtime {
            r.mtime = si;
        }
        r
    })
}

/// Parse `$MFT` of an NTFS volume mounted at `mount` (e.g. `/Volumes/gggggg`).
pub fn scan_ntfs_mft<F: FnMut(usize)>(
    mft_path: &str,
    mount: &str,
    mut progress: F,
) -> Result<VolumeIndex, String> {
    let f = File::open(mft_path).map_err(|e| format!("open {}: {}", mft_path, e))?;
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let nrec = (len as usize) / REC;
    let mount = mount.trim_end_matches('/').to_string();
    let mut vi = VolumeIndex::new(&mount, VolKind::Ntfs);

    let mut rd = BufReader::with_capacity(8 * 1024 * 1024, f);
    let mut rec = [0u8; REC];
    // (parent_rec, entry_id) so parents can be resolved in a second pass
    let mut pending: Vec<(u32, u32)> = Vec::with_capacity(nrec);
    let mut rec_to_id: Vec<u32> = vec![NO_ID; nrec];
    if nrec > 5 {
        rec_to_id[5] = vi.root_id;
    }
    let mut since = 0usize;
    for i in 0..nrec {
        if rd.read_exact(&mut rec).is_err() {
            break;
        }
        if &rec[0..4] != b"FILE" {
            continue;
        }
        let flags = le16(&rec, 0x16);
        if flags & 1 == 0 || le64(&rec, 0x20) != 0 {
            continue;
        }
        if i == 5 {
            continue; // root directory "."
        }
        let raw = match parse_record(&mut rec) {
            Some(r) => r,
            None => continue,
        };
        if raw.name.is_empty() || is_appledouble(&raw.name) {
            continue;
        }
        if raw.parent_rec == 5 && is_ntfs_meta(&raw.name) {
            continue;
        }
        let fl = F_ALIVE | if raw.is_dir { F_DIR } else { 0 };
        let id = vi.insert_entry(NO_PARENT, &raw.name, fl, raw.size, raw.mtime);
        rec_to_id[i] = id;
        pending.push((raw.parent_rec, id));
        if i - since >= 100_000 {
            since = i;
            progress(i);
        }
    }
    progress(nrec);
    // second pass: resolve parents
    for (prec, id) in pending {
        let parent = if (prec as usize) < nrec && rec_to_id[prec as usize] != NO_ID {
            rec_to_id[prec as usize]
        } else {
            vi.root_id
        };
        vi.entries[id as usize].parent = parent;
        vi.children.entry(parent).or_default().push(id);
    }
    // third pass: classify system/cache/app-internal entries for the Clean filter
    for id in 0..vi.entries.len() as u32 {
        let (alive, is_dir, size, name_owned) = {
            let e = &vi.entries[id as usize];
            (e.is_alive(), e.is_dir(), e.size, vi.name(id).to_string())
        };
        if !alive {
            continue;
        }
        let path = vi.path_of(id);
        if is_junk_path(&path, &name_owned, is_dir, size) {
            vi.entries[id as usize].flags |= F_JUNK;
        }
    }
    progress(nrec);
    Ok(vi)
}
