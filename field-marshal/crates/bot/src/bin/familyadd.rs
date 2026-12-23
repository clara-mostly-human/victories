//! familyadd: lists solved positions by what they have in common, for `marshal::family`.
//!
//!   familyadd STORE.kin [--least 5] [--positions FILE.jsonl]... [--games DIR]... FILE...
//!   familyadd STORE.kin --check [--least 5] [--positions ...] [--games ...] FILE...
//!
//! FILE: lines of answers (`grow3`; .jsonl or .jsonl.gz), those `storeadd` takes: every depth from --least on with a worth. Where
//! their positions are: `marshal::answers`. A file taken once is not read again (STORE.kin.took). The file is written beside
//! itself and moved into place.
//!
//! --check: nothing is written. For each answer of the files: does its worth lie between what the relatives in STORE.kin say, the
//! position itself left out? And how often do they say something.

use marshal::answers::{bytes, lines, Places};
use marshal::family::{members, read, write, FamilyBook, Members};
use marshal::window::Window;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

/// Worths are written with 3 places.
const ROUNDED: f32 = 0.0021;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut opt = |k: &str| -> Vec<String> {
        let mut l = Vec::new();
        while let Some(i) = args.iter().position(|a| a == k) {
            args.remove(i);
            l.push(args.remove(i));
        }
        l
    };
    let least: u64 = opt("--least").last().map_or(5, |v| v.parse().expect("--least TICKS"));
    let mut places = Places::new(&opt("--positions"), &opt("--games"));
    let check = args.iter().position(|a| a == "--check").map(|i| args.remove(i)).is_some();
    let to = PathBuf::from(args.remove(0));
    if check {
        return compare(&to, &args, least, &mut places);
    }
    let took_file = PathBuf::from(format!("{}.took", to.display()));
    let mut took: HashSet<String> = std::fs::read_to_string(&took_file).unwrap_or_default().lines().map(str::to_string).collect();
    let windows: Vec<Window> = places.engines.iter().map(|e| Window::new(e)).collect();
    let mut all: Members = if to.exists() { read(&to).expect("the old one") } else { BTreeMap::new() };
    let before = all.len();
    let (mut files, mut used, mut lost, mut other) = (0, 0usize, 0usize, 0usize);
    for f in &args {
        let p = Path::new(f);
        let Ok(size) = std::fs::metadata(p).map(|m| m.len()) else { continue };
        let n = format!("{} {size}", p.file_name().unwrap_or_default().to_string_lossy());
        if took.contains(&n) {
            continue;
        }
        let b = match bytes(p) {
            Ok(b) => b,
            Err(e) => {
                println!("{f}: {e}: left for the next time");
                continue;
            }
        };
        for v in lines(&b) {
            let Some(rows) = v["rows"].as_array() else { continue };
            let worths: Vec<(u32, f32)> = rows.iter().filter_map(|r| Some((r["d"].as_u64().filter(|d| *d >= least)? as u32, r["worth"].as_f64()? as f32))).collect();
            if worths.is_empty() {
                continue;
            }
            // (where a kill counted no more than the hp it took, only those where nobody can die: as `Book` has it)
            let kills = v["kill"].as_bool() == Some(true);
            let Some((i, s, x)) = places.of(&v) else {
                lost += 1;
                continue;
            };
            used += 1;
            for (d, w) in worths {
                if !kills && windows[i].can_die(&s, d) {
                    continue;
                }
                for (k, w) in members(&windows[i], &s, x, d, w) {
                    other += all.insert(k, w).is_some_and(|was| (was - w).abs() > ROUNDED) as usize;
                }
            }
        }
        took.insert(n);
        files += 1;
    }
    let part = PathBuf::from(format!("{}.new", to.display()));
    write(&part, &all).expect("written");
    std::fs::rename(&part, &to).expect("moved into place");
    let mut names: Vec<&String> = took.iter().collect();
    names.sort();
    std::fs::write(&took_file, names.iter().map(|n| format!("{n}\n")).collect::<String>()).expect("the names of the files taken");
    println!("{files} files, {used} positions used, {lost} without their position; {before} members before, {} now; another worth than before {other}", all.len());
}

fn compare(family: &Path, files: &[String], least: u64, places: &mut Places) {
    let book = FamilyBook::open(family).expect("the family file");
    // by ticks: answers, those with a least and a most worth, both the same, a least that is the worth, and worths outside
    let mut by: BTreeMap<u32, [usize; 6]> = BTreeMap::new();
    for v in files.iter().flat_map(|f| lines(&bytes(Path::new(f)).expect("a file")).collect::<Vec<_>>()) {
        let Some(rows) = v["rows"].as_array() else { continue };
        let Some((i, s, x)) = places.of(&v) else { continue };
        for r in rows {
            let (Some(d), Some(w)) = (r["d"].as_u64().filter(|d| *d >= least), r["worth"].as_f64().map(|w| w as f32)) else { continue };
            let [low, high] = book.limits(places.engines[i], &s, x, d as u32, false);
            let n = by.entry(d as u32).or_default();
            let outside = low.is_some_and(|l| l > w + ROUNDED) || high.is_some_and(|h| h < w - ROUNDED);
            let counts = [true, low.is_some(), high.is_some(), low.is_some_and(|l| high.is_some_and(|h| h - l <= 0.05)), low.is_some_and(|l| w - l <= 0.05), outside];
            n.iter_mut().zip(counts).for_each(|(n, c)| *n += c as usize);
            if outside && n[5] <= 5 {
                println!("OUTSIDE: {} tick {} for {x} at {d} ticks: worth {w}, relatives say {low:?} to {high:?}", v["g"], s.tick);
            }
        }
    }
    for (d, n) in by {
        println!("{d} ticks: {} answers; a relative says the least for {}, the most for {}, both the same for {}; the least is the worth for {}; outside {}", n[0], n[1], n[2], n[3], n[4], n[5]);
    }
}
