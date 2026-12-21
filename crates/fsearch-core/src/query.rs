//! FSearch query parser and evaluator.
use crate::store::*;
use rayon::prelude::*;
use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub enum SortBy {
    Name,
    Path,
    Size,
    Mtime,
    Ext,
}

#[derive(Serialize, Debug, Clone)]
pub struct Row {
    pub id: u64,
    pub name: String,
    pub path: String,
    pub size: u64,
    pub mtime: i64,
    pub is_dir: bool,
}

#[derive(Serialize, Debug)]
pub struct SearchResult {
    pub total: usize,
    pub elapsed_ms: f64,
    pub rows: Vec<Row>,
}

#[derive(Clone, Copy, Debug)]
enum CmpOp {
    Eq,
    Gt,
    Ge,
    Lt,
    Le,
}

fn parse_op(s: &str) -> (CmpOp, &str) {
    if let Some(r) = s.strip_prefix(">=") {
        (CmpOp::Ge, r)
    } else if let Some(r) = s.strip_prefix("<=") {
        (CmpOp::Le, r)
    } else if let Some(r) = s.strip_prefix('>') {
        (CmpOp::Gt, r)
    } else if let Some(r) = s.strip_prefix('<') {
        (CmpOp::Lt, r)
    } else if let Some(r) = s.strip_prefix('=') {
        (CmpOp::Eq, r)
    } else {
        (CmpOp::Eq, s)
    }
}

fn cmp_num(op: CmpOp, a: u64, b: u64) -> bool {
    match op {
        CmpOp::Eq => a == b,
        CmpOp::Gt => a > b,
        CmpOp::Ge => a >= b,
        CmpOp::Lt => a < b,
        CmpOp::Le => a <= b,
    }
}

#[derive(Clone, Debug)]
enum Filter {
    NameSub(String, bool),
    PathSub(String, bool),
    Regex(Regex),
    Wildcard(Regex),
    Ext(Vec<String>),
    Size(CmpOp, u64),
    DateMod(CmpOp, (i32, u32, u32)),
    Type(bool),
}

#[derive(Clone, Debug)]
struct Term {
    neg: bool,
    f: Filter,
}

#[derive(Clone, Debug, Default)]
pub struct Query {
    alts: Vec<Vec<Term>>,
    pub is_empty: bool,
}

fn glob_to_regex(pat: &str, case_sensitive: bool) -> Option<Regex> {
    let mut re = String::new();
    if !case_sensitive {
        re.push_str("(?i)");
    }
    re.push('^');
    for ch in pat.chars() {
        match ch {
            '*' => re.push_str(".*"),
            '?' => re.push('.'),
            c => {
                if "\\.+()|[]{}^$".contains(c) {
                    re.push('\\');
                }
                re.push(c);
            }
        }
    }
    re.push('$');
    Regex::new(&re).ok()
}

fn parse_date(s: &str) -> Option<(i32, u32, u32)> {
    let parts: Vec<&str> = s.split(|c| c == '-' || c == '/').collect();
    if parts.len() != 3 {
        return None;
    }
    let y: i32 = parts[0].parse().ok()?;
    let m: u32 = parts[1].parse().ok()?;
    let d: u32 = parts[2].parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    Some((y, m, d))
}

fn parse_size(s: &str) -> Option<(CmpOp, u64)> {
    let (op, rest) = parse_op(s);
    let rest = rest.trim();
    let lower = rest.to_ascii_lowercase();
    let (num_str, mult): (&str, u64) = if let Some(x) = lower.strip_suffix("tb") {
        (x, 1024 * 1024 * 1024 * 1024)
    } else if let Some(x) = lower.strip_suffix("gb") {
        (x, 1024 * 1024 * 1024)
    } else if let Some(x) = lower.strip_suffix("mb") {
        (x, 1024 * 1024)
    } else if let Some(x) = lower.strip_suffix("kb") {
        (x, 1024)
    } else if let Some(x) = lower.strip_suffix('b') {
        (x, 1)
    } else {
        (&lower, 1)
    };
    let v: f64 = num_str.trim().parse().ok()?;
    if v < 0.0 {
        return None;
    }
    Some((op, (v * mult as f64) as u64))
}

fn split_tokens(input: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quote = false;
    let mut had_quote = false;
    for ch in input.chars() {
        match ch {
            '"' => {
                in_quote = !in_quote;
                had_quote = true;
            }
            c if c.is_whitespace() && !in_quote => {
                if !cur.is_empty() || had_quote {
                    out.push(std::mem::take(&mut cur));
                    had_quote = false;
                }
            }
            '|' if !in_quote => {
                if !cur.is_empty() || had_quote {
                    out.push(std::mem::take(&mut cur));
                    had_quote = false;
                }
                out.push("|".to_string());
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() || had_quote {
        out.push(cur);
    }
    out
}

impl Query {
    pub fn parse(input: &str) -> Query {
        let tokens = split_tokens(input);
        // global case sensitivity
        let mut case_sensitive = false;
        for t in &tokens {
            let tl = t.to_ascii_lowercase();
            if tl == "case:" {
                case_sensitive = true;
            } else if tl == "nocase:" {
                case_sensitive = false;
            }
        }
        let mut alts: Vec<Vec<Term>> = vec![Vec::new()];
        for t in tokens {
            if t.is_empty() {
                continue;
            }
            let tl = t.to_ascii_lowercase();
            if tl == "case:" || tl == "nocase:" {
                continue;
            }
            if t == "|" {
                if !alts.last().map(|a| a.is_empty()).unwrap_or(true) {
                    alts.push(Vec::new());
                }
                continue;
            }
            if let Some(term) = parse_term(&t, case_sensitive) {
                alts.last_mut().unwrap().push(term);
            }
        }
        alts.retain(|a| !a.is_empty());
        let is_empty = alts.is_empty();
        Query { alts, is_empty }
    }

    /// Evaluate against one volume; returns matching entry ids.
    /// `clean` hides system / cache / app-internal / fragment entries (F_JUNK).
    pub fn eval_volume(&self, vi: &VolumeIndex, clean: bool) -> Vec<u32> {
        if vi.scanning {
            return Vec::new();
        }
        let entries = &vi.entries;
        let n = entries.len();
        let out: Vec<u32> = (0..n)
            .into_par_iter()
            .filter_map(|i| {
                let e = &entries[i];
                if !e.is_alive() || i as u32 == vi.root_id {
                    return None;
                }
                if clean && e.flags & F_JUNK != 0 {
                    return None;
                }
                if self.is_empty {
                    return Some(i as u32);
                }
                let name = vi.name(i as u32);
                for alt in &self.alts {
                    let mut ok = true;
                    for term in alt {
                        let m = match &term.f {
                            Filter::NameSub(needle, cs) => name_contains(name, needle, *cs),
                            Filter::PathSub(needle, cs) => {
                                let p = vi.path_of(i as u32);
                                name_contains(&p, needle, *cs)
                            }
                            Filter::Regex(re) => re.is_match(name),
                            Filter::Wildcard(re) => re.is_match(name),
                            Filter::Ext(exts) => {
                                let nl = name.to_ascii_lowercase();
                                exts.iter().any(|x| nl.len() > x.len() + 1 && nl.ends_with(x) && nl.as_bytes()[nl.len() - x.len() - 1] == b'.')
                            }
                            Filter::Size(op, v) => !e.is_dir() && cmp_num(*op, e.size, *v),
                            Filter::DateMod(op, d) => {
                                let ed = unix_to_local_date(e.mtime);
                                let ord = ed.cmp(d);
                                match op {
                                    CmpOp::Eq => ord == std::cmp::Ordering::Equal,
                                    CmpOp::Gt => ord == std::cmp::Ordering::Greater,
                                    CmpOp::Ge => ord != std::cmp::Ordering::Less,
                                    CmpOp::Lt => ord == std::cmp::Ordering::Less,
                                    CmpOp::Le => ord != std::cmp::Ordering::Greater,
                                }
                            }
                            Filter::Type(want_dir) => e.is_dir() == *want_dir,
                        };
                        if m == term.neg {
                            ok = false;
                            break;
                        }
                    }
                    if ok {
                        return Some(i as u32);
                    }
                }
                None
            })
            .collect();
        out
    }
}

fn parse_term(tok: &str, case_sensitive: bool) -> Option<Term> {
    let mut neg = false;
    let mut t = tok;
    if let Some(r) = t.strip_prefix('!') {
        neg = true;
        t = r;
    }
    if t.is_empty() {
        return None;
    }
    let lower = t.to_ascii_lowercase();
    // filter prefixes (case-insensitive prefix match)
    let make = |f: Filter| Some(Term { neg, f });
    if let Some(v) = strip_prefix_ci(t, "ext:") {
        let exts: Vec<String> = v
            .split(|c| c == ';' || c == ',')
            .map(|s| s.trim().trim_start_matches('.').to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        if exts.is_empty() {
            return None;
        }
        return make(Filter::Ext(exts));
    }
    if let Some(v) = strip_prefix_ci(t, "size:") {
        if let Some((op, n)) = parse_size(v) {
            return make(Filter::Size(op, n));
        }
        return None;
    }
    if let Some(v) = strip_prefix_ci(t, "dm:") {
        let (op, ds) = parse_op(v);
        if let Some(d) = parse_date(ds) {
            return make(Filter::DateMod(op, d));
        }
        return None;
    }
    if let Some(v) = strip_prefix_ci(t, "path:") {
        if v.is_empty() {
            return None;
        }
        return make(Filter::PathSub(v.to_string(), case_sensitive));
    }
    if let Some(v) = strip_prefix_ci(t, "name:") {
        if v.is_empty() {
            return None;
        }
        return make(Filter::NameSub(v.to_string(), case_sensitive));
    }
    if let Some(v) = strip_prefix_ci(t, "type:") {
        let vl = v.to_ascii_lowercase();
        if vl == "file" {
            return make(Filter::Type(false));
        } else if vl == "folder" || vl == "dir" {
            return make(Filter::Type(true));
        }
        return None;
    }
    if lower == "folder:" {
        return make(Filter::Type(true));
    }
    if lower == "file:" {
        return make(Filter::Type(false));
    }
    if let Some(v) = strip_prefix_ci(t, "regex:") {
        let pat = if case_sensitive { v.to_string() } else { format!("(?i){}", v) };
        if let Ok(re) = Regex::new(&pat) {
            return make(Filter::Regex(re));
        }
        return None;
    }
    if t.contains('*') || t.contains('?') {
        if let Some(re) = glob_to_regex(t, case_sensitive) {
            return make(Filter::Wildcard(re));
        }
    }
    make(Filter::NameSub(t.to_string(), case_sensitive))
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() >= prefix.len() && s.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes()) {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

fn name_contains(hay: &str, needle: &str, case_sensitive: bool) -> bool {
    if needle.is_empty() {
        return true;
    }
    if case_sensitive {
        return hay.contains(needle);
    }
    if needle.is_ascii() {
        contains_ci(hay.as_bytes(), needle.as_bytes())
    } else {
        hay.to_lowercase().contains(&needle.to_lowercase())
    }
}

fn unix_to_local_date(secs: i64) -> (i32, u32, u32) {
    unsafe {
        let t = secs as libc::time_t;
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        (tm.tm_year + 1900, (tm.tm_mon + 1) as u32, tm.tm_mday as u32)
    }
}

pub fn format_size(size: u64) -> String {
    if size < 1024 {
        format!("{} B", size)
    } else if size < 1024 * 1024 {
        format!("{:.1} KB", size as f64 / 1024.0)
    } else if size < 1024 * 1024 * 1024 {
        format!("{:.1} MB", size as f64 / (1024.0 * 1024.0))
    } else if size < 1024u64 * 1024 * 1024 * 1024 {
        format!("{:.2} GB", size as f64 / (1024.0 * 1024.0 * 1024.0))
    } else {
        format!("{:.2} TB", size as f64 / (1024.0 * 1024.0 * 1024.0 * 1024.0))
    }
}
