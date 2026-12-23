//! workadd: puts what bots worked out in their games (`marshal::worked`) together in one file.
//!
//!   workadd ALL.work [--least TICKS] [--store OUT.store] FILE.work[.gz]...
//!
//! ALL.work holds each thing said of a position once, by key (`Record::name`), as a file of the same kind. The ticks are part of
//! the key, so that a deeper answer and a shallower one stand side by side and neither takes the other's place. Of two limits
//! the lower stays; a limit goes where the worth is known. Two worths that differ are a fault in one of the
//! solves: both are printed, the first stays, and it ends in exit status 1.
//! --store OUT.store: the worths with the turns of both, as a store of today's kind with its gists, for `storeadd`.
//! A file taken once is not read again (ALL.work.took keeps names and sizes); one that has grown is. ALL.work is written beside
//! itself and moved into place.

use marshal::store::{gists_path, write_gists, Answer, Store, Sure, MOVES, PARTS};
use marshal::worked::{gives, read, Name, Record, Said};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};

fn bytes(p: &Path) -> std::io::Result<Vec<u8>> {
    if p.extension().is_some_and(|x| x == "gz") {
        let out = std::process::Command::new("gzip").arg("-dc").arg(p).output()?;
        return if out.status.success() { Ok(out.stdout) } else { Err(std::io::Error::other("cannot be unpacked")) };
    }
    std::fs::read(p)
}

/// Worths no farther apart are the same (the mixes are solved to within this).
const SAME: f32 = 2e-3;

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let least: u8 = match args.iter().position(|a| a == "--least") {
        Some(i) => {
            args.remove(i);
            args.remove(i).parse().expect("--least TICKS")
        }
        None => 3,
    };
    let store = args.iter().position(|a| a == "--store").map(|i| {
        args.remove(i);
        PathBuf::from(args.remove(i))
    });
    let to = PathBuf::from(args.remove(0));
    let took_file = PathBuf::from(format!("{}.took", to.display()));
    let mut took: HashSet<String> = std::fs::read_to_string(&took_file).unwrap_or_default().lines().map(str::to_string).collect();
    let mut all: HashMap<Name, Record> = HashMap::new();
    let mut faults = 0usize;
    let mut put = |all: &mut HashMap<Name, Record>, r: Record| -> bool {
        match all.entry(r.name()) {
            std::collections::hash_map::Entry::Vacant(v) => {
                v.insert(r);
                true
            }
            std::collections::hash_map::Entry::Occupied(mut o) => {
                let was = o.get_mut();
                if r.said == Said::Worth {
                    if (r.v - was.v).abs() > SAME {
                        faults += 1;
                        println!("TWO WORTHS over {} ticks: {} and {} at {:032x}", r.ticks, was.v, r.v, r.key);
                    } else if r.mix.iter().zip(&was.mix).any(|(a, b)| b.is_empty() && !a.is_empty()) {
                        *was = r;
                    }
                } else if r.said == Said::Gives {
                    // (the one worked out over more ticks)
                    let fewer = |r: &Record| (r.mix.iter().flatten().map(|m| gives(m.1).1).sum::<u32>(), usize::MAX - r.mix[0].len() - r.mix[1].len());
                    if fewer(&r) < fewer(was) {
                        *was = r;
                    }
                } else if r.v < was.v {
                    *was = r;
                }
                false
            }
        }
    };
    if to.exists() {
        let (_, l) = read(&bytes(&to).expect("the old one")).unwrap_or_else(|| panic!("{}: not a file of worked-out positions, or one with other keys", to.display()));
        l.into_iter().for_each(|r| drop(put(&mut all, r)));
    }
    let before = all.len();
    let mut files = 0;
    for f in &args {
        let p = Path::new(f);
        let Ok(size) = std::fs::metadata(p).map(|m| m.len()) else { continue };
        let name = format!("{} {size}", p.file_name().unwrap_or_default().to_string_lossy());
        if took.contains(&name) {
            continue;
        }
        let b = match bytes(p) {
            Ok(b) => b,
            Err(e) => {
                println!("{f}: {e}: left for the next time");
                continue;
            }
        };
        let Some((what, l)) = read(&b) else {
            println!("{f}: not a file of worked-out positions, or one with other keys");
            continue;
        };
        let (n, mut new) = (l.len(), 0);
        for r in l.into_iter().filter(|r| r.ticks >= least) {
            new += put(&mut all, r) as usize;
        }
        println!("{f}: {} of {n} records are new ({})", new, what["map"].as_str().unwrap_or("?"));
        took.insert(name);
        files += 1;
    }
    // (a limit says nothing more where the worth is known)
    let worths: HashMap<u128, f32> = all.values().filter(|r| r.said == Said::Worth).map(|r| (r.key, r.v)).collect();
    let mut under = 0usize;
    all.retain(|n, r| {
        let Some(v) = worths.get(&n.0) else { return true };
        let most = match n.1 {
            Said::First => *v,
            Said::Second => -*v,
            _ => return true,
        };
        if r.v < most - SAME {
            under += 1;
            println!("A LIMIT UNDER THE WORTH over {} ticks: {} and {most} at {:032x}", r.ticks, r.v, r.key);
        }
        false
    });
    let mut l: Vec<(&Name, &Record)> = all.iter().collect();
    l.sort_by_key(|(n, _)| (n.0, n.1 as u8));
    let mut out = marshal::worked::head_of(serde_json::json!({ "records": l.len() }));
    l.iter().for_each(|(_, r)| r.put(&mut out));
    let part = PathBuf::from(format!("{}.part", to.display()));
    std::fs::File::create(&part).and_then(|mut f| f.write_all(&out).and_then(|()| f.sync_all())).expect("written");
    std::fs::rename(&part, &to).expect("moved into place");
    if let Some(p) = store {
        // the one with a mix it had to be cut down for is left out, as an answer to play it would be wrong
        let mut both: BTreeMap<u128, Answer> = BTreeMap::new();
        let mut near: Vec<u64> = Vec::new();
        for (_, r) in l.iter().filter(|(n, r)| n.1 == Said::Worth && r.mix.iter().all(|m| !m.is_empty() && m.len() <= MOVES * PARTS)) {
            for (z, k) in [r.key, r.other.0].into_iter().enumerate() {
                let (worth, moves) = (if z == 0 { r.v } else { -r.v }, r.mix[z].clone());
                both.insert(k, Answer { depth: r.ticks, worth, moves, cut: false, sure: Sure::Unknown, kill: true });
            }
            near.extend((r.other.1 != 0).then_some(r.other.1));
        }
        Store::write_all(&p, both.iter().map(|(k, a)| (*k, a))).expect("the store");
        write_gists(&gists_path(&p), near).expect("its gists");
        println!("{}: {} answers", p.display(), both.len());
    }
    let mut names: Vec<&String> = took.iter().collect();
    names.sort();
    std::fs::write(&took_file, names.iter().map(|n| format!("{n}\n")).collect::<String>()).expect("the names of the files taken");
    println!("{files} files; {before} records before, {} now, {:.1} MB", l.len(), out.len() as f64 / 1e6);
    let mut by: BTreeMap<(u8, u8), usize> = BTreeMap::new();
    for (n, r) in &l {
        *by.entry((r.ticks, n.1 as u8)).or_default() += 1;
    }
    for ((t, s), n) in by.iter().rev() {
        println!("  {t} ticks, {}: {n}", ["worth", "first no more than", "second no more than", "first guarantees no more than", "second guarantees no more than"][*s as usize]);
    }
    std::process::exit((faults + under > 0) as i32);
}
