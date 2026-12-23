//! storeadd: puts solved positions into the one store the bot plays from (`marshal::store`).
//!
//!   storeadd STORE [--least 5] [--games DIR]... [--threads T] [--positions OUT.jsonl] [--gists FILE]... FILE...
//!
//! FILE can be
//!   - a store of a fill (`X.store`, `X.store.r3`, `X.store.log`, or a first part of one), with `X.store.gists` where there is one;
//!   - a list of answers (`.jsonl`, `.jsonl.gz`), as grow3 writes them, or joined with the whole
//!     situation as in solver-race/answers-for-nets. A line without its situation is looked for
//!     in the games of the --games folders.
//! A line with `"kill": true` was solved with a kill counted as winning: its answers take the
//! place of those for hp alone. Answers of fewer than --least ticks are left out. Both fighters' sides of a position go in.
//!
//! --positions OUT.jsonl also writes the whole position behind each line used: map, state, seat x,
//! game and tick when the line has them, and the worth for x by ticks solved. (A fill's own store
//! holds no positions, only their fingerprints.)
//!
//! STORE.gists is kept beside the store: `Window::gist` of every position whose answer went in with
//! its position, so that a search can tell most positions the store does not have in a moment
//! (`View::find_both`). --gists FILE adds those of the positions in FILE (as --positions writes
//! them) that the store has an answer for: once, for answers taken before.
//!
//! --not FILE takes the answers whose fingerprints are in the store FILE out, once (STORE.took keeps its name), and takes none of
//! them from any file again but those with "-again" in their name: what a fault in the solver touched, until it is solved again.
//!
//! A file taken once is not read again (STORE.took keeps their names and sizes), so the same
//! command with all the files of a fill adds what is new since the last time. Each position held
//! twice is compared: another worth is a fault in one of the two, is printed, and ends in exit
//! status 1 (the answer that was there first stays). The store is written beside itself and moved
//! into place, so a bot that has it open goes on with the old one.

use marshal::store::{gists, gists_path, write_gists, Answer, Store, Sure, RECORD, VERSION};
use marshal::window::{Window, TICKS};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::replay::parse_replay;
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, State};

const MAPS: [&str; 3] = ["columns-21", "pillars-21", "arena-21"];

fn all_of(path: &Path) -> Vec<u8> {
    if path.extension().is_some_and(|x| x == "gz") {
        let out = std::process::Command::new("gzip").arg("-dc").arg(path).output().expect("gzip");
        assert!(out.status.success(), "{}: cannot be unpacked", path.display());
        return out.stdout;
    }
    let mut all = Vec::new();
    std::fs::File::open(path).and_then(|mut f| f.read_to_end(&mut all)).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    all
}

/// The answers of a fill's own file: a record that goes on in the next ones is put together again.
fn records(path: &Path, bytes: &[u8]) -> Vec<(u128, Answer)> {
    assert!(bytes.len() >= 16 && &bytes[..8] == b"VSTORE01", "{}: not a store", path.display());
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    assert!(word(8) as usize == RECORD && word(12) == VERSION, "{}: a store of version {}, this is {VERSION}", path.display(), word(12));
    let all: HashMap<u128, &[u8]> = bytes[16..].chunks_exact(RECORD).map(|r| (u128::from_be_bytes(r[..16].try_into().unwrap()), r)).collect();
    let goes_on = |k: &u128| all.get(k).is_some_and(|r| r[17] & 0x80 != 0);
    let mut out = Vec::new();
    for (k, r) in &all {
        if goes_on(&k.wrapping_sub(1)) {
            continue;
        }
        let (mut a, mut more) = Answer::read(r);
        let mut j = 1u128;
        while more {
            let Some(r) = all.get(&k.wrapping_add(j)) else {
                a.cut = true;
                break;
            };
            let (b, m) = Answer::read(r);
            a.moves.extend(b.moves);
            (more, j) = (m, j + 1);
        }
        out.push((*k, a));
    }
    out
}

struct Maps {
    all: Vec<(Engine, usize)>,
}

impl Maps {
    /// The situation `v` on the map `name`. A situation does not say which map it is of, and two
    /// of ours have the same pads: the line has to say (`map`), or else the file's name. It has
    /// to read back the same, so that nothing of it is lost on the way.
    fn of(&self, v: &Value, name: Option<&str>) -> Result<(&Engine, State), &'static str> {
        let name = name.ok_or("neither the line nor the file's name says which map")?;
        let e = self.all.iter().map(|m| &m.0).find(|e| e.map.name == name).ok_or("a map that is not ours")?;
        let s = marshal::situation::from_json(e, v).ok_or("a situation that is not of its map")?;
        if marshal::situation::to_json(e, &s) != *v {
            return Err("a situation that does not read back the same");
        }
        Ok((e, s))
    }
}

/// A turn of a joined list: its place in the turn list, or itself.
fn turn_of(v: &Value, list: &[Value], e: &Engine) -> Option<RawTurn> {
    let t = match v.as_u64() {
        Some(i) => list.get(i as usize)?,
        None => v,
    };
    let a = t.as_array()?;
    let mut o = serde_json::json!({ "move": a.first()?, "dash": a.get(1)? });
    if !a.get(2)?.is_null() {
        o["attack"] = serde_json::json!({ "name": a[2], "target": a.get(3)? });
    }
    Some(RawTurn::from_json(Some(&o), &e.rules))
}

#[derive(Default)]
struct Read1 {
    lines: usize,
    /// lines that could not be used, by reason
    bad: HashMap<&'static str, usize>,
    found: Vec<(u128, Answer)>,
    /// `Window::gist` of each position and number of ticks
    gists: Vec<u64>,
    /// the positions themselves, as lines (--positions)
    whole: Vec<String>,
}

fn lines_of(maps: &Maps, bytes: &[u8], file: &str, games: &HashMap<String, PathBuf>, least: u32, whole: bool) -> Read1 {
    let mut out = Read1::default();
    let of_file = MAPS.iter().copied().filter(|m| file.contains(m.trim_end_matches("-21"))).collect::<Vec<_>>();
    let of_file = if of_file.len() == 1 { Some(of_file[0]) } else { None };
    let wins: Vec<Window> = maps.all.iter().map(|(e, _)| Window::new(e)).collect();
    let mut met: HashMap<String, Option<(usize, Vec<State>)>> = HashMap::new();
    for l in bytes.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
        out.lines += 1;
        let mut position = None;
        let one = (|| -> Result<(Vec<(u128, Answer)>, Vec<u64>), &'static str> {
            let v: Value = serde_json::from_slice(l).map_err(|_| "cut off")?;
            let joined = v.get("answers").is_some();
            // solved with a kill counted as winning
            let kill = v.get("kill").is_some_and(|k| k.as_bool() == Some(true) || k.as_f64().is_some_and(|k| k > 0.0));
            let map = v.get("map").and_then(Value::as_str).or(of_file);
            let (e, s) = match v.get("state") {
                Some(st) if map.is_some() || v.get("g").and_then(Value::as_str).is_none_or(|g| !games.contains_key(g)) => maps.of(st, map)?,
                _ => {
                    let g = v["g"].as_str().ok_or("no game")?;
                    let t = v["t"].as_i64().ok_or("no tick")? as usize;
                    let path = games.get(g).ok_or("its game is not in --games")?;
                    let game = met.entry(g.to_string()).or_insert_with(|| {
                        let r = parse_replay(&std::fs::read_to_string(path).ok()?).ok()?;
                        let i = maps.all.iter().position(|(e, _)| e.map.name == r.engine.map.name && e.rules.hash == r.engine.rules.hash && e.rules.legacy_pickups == r.engine.rules.legacy_pickups)?;
                        let mut s = r.engine.new_match(r.seed);
                        let mut all = vec![s];
                        for t in &r.ticks {
                            if s.result.is_some() {
                                break;
                            }
                            r.engine.step(&mut s, &t.turns);
                            all.push(s);
                        }
                        Some((i, all))
                    });
                    let (i, all) = game.as_ref().ok_or("its game is of other rules")?;
                    (&maps.all[*i].0, *all.get(t).filter(|s| s.tick as usize == t).ok_or("its game has no such tick")?)
                }
            };
            // (`grow3 --no-shots 1`: the answer is of the game's position without its shots)
            let mut s = s;
            if v.get("no_shots").and_then(Value::as_bool) == Some(true) {
                s.n_projectiles = 0;
            }
            let win = &wins[maps.all.iter().position(|(o, _)| std::ptr::eq(o, e)).unwrap()];
            let x = v.get(if joined { "us" } else { "x" }).and_then(Value::as_u64).ok_or("no seat")? as usize;
            let mut put = Vec::new();
            let mut gists = Vec::new();
            let mut worths = serde_json::Map::new();
            let mut add = |d: u32, worth: f64, mixes: [Vec<(RawTurn, f32)>; 2], sure: [Option<Option<Vec<RawTurn>>>; 2]| -> Result<(), &'static str> {
                worths.insert(d.to_string(), worth.into());
                gists.extend(win.gist(&s, d));
                for (i, (mix, sure)) in mixes.into_iter().zip(sure).enumerate() {
                    let seat = if i == 0 { x } else { 1 - x };
                    let (k, sym) = win.key(&s, seat, d);
                    let o = s.fighters[seat].pos;
                    let mut a = Answer::of(d, if i == 0 { worth } else { -worth }, &mix, o, sym).ok_or("an answer with no turn")?;
                    if let Some(sure) = sure {
                        a = a.with_sure(sure.as_deref(), o, sym);
                    }
                    a.kill = kill;
                    put.push((k, a));
                }
                Ok(())
            };
            if joined {
                let lists = ["turns_us", "turns_them"].map(|k| v[k].as_array().cloned().unwrap_or_default());
                let answers = v["answers"].as_object().ok_or("no answers")?;
                for (d, a) in answers {
                    let d: u32 = d.parse().map_err(|_| "a depth that is no number")?;
                    if d < least {
                        continue;
                    }
                    let mix = |k: &str, l: &[Value]| -> Option<Vec<(RawTurn, f32)>> { a[k].as_array()?.iter().map(|m| Some((turn_of(m.get(0)?, l, e)?, m.get(1)?.as_f64()? as f32))).collect() };
                    let sure = |k: &str, l: &[Value]| -> Option<Option<Vec<RawTurn>>> {
                        match a.get(k)? {
                            Value::String(t) if t == "all" => Some(None),
                            Value::Array(t) => Some(Some(t.iter().filter_map(|t| turn_of(t, l, e)).collect())),
                            _ => None,
                        }
                    };
                    let mixes = [mix("us", &lists[0]).ok_or("a turn that is not on its list")?, mix("them", &lists[1]).ok_or("a turn that is not on its list")?];
                    add(d, a["worth"].as_f64().ok_or("no worth")?, mixes, [sure("ties_us", &lists[0]), sure("ties_them", &lists[1])])?;
                }
            } else {
                // --ties: a row of its own with the places of the equally good turns in `turns`
                let lists = v.get("turns").and_then(|t| Some([t.get(0)?.as_array()?.clone(), t.get(1)?.as_array()?.clone()])).unwrap_or_default();
                let sure = |d: u64, k: &str, l: &[Value]| -> Option<Option<Vec<RawTurn>>> {
                    let r = v["rows"].as_array()?.iter().find(|r| r.get("ties").and_then(Value::as_u64) == Some(d))?;
                    match r.get(k)? {
                        Value::String(t) if t == "all" => Some(None),
                        Value::Array(t) if !l.is_empty() && t.len() == l.len() => Some(None),
                        Value::Array(t) => Some(Some(t.iter().map(|t| turn_of(t, l, e)).collect::<Option<Vec<_>>>()?)),
                        _ => None,
                    }
                };
                // `ask`: some turns of x and what each gives up, instead of the whole list
                let asked = |d: u64| -> Option<Option<Vec<RawTurn>>> {
                    let r = v["rows"].as_array()?.iter().find(|r| r.get("asked").and_then(Value::as_u64) == Some(d))?;
                    let good: Vec<RawTurn> = r["ours"].as_array()?.iter().filter(|t| t.get(1).and_then(Value::as_f64).is_some_and(|u| u.abs() < 0.005)).map(|t| RawTurn::from_json(t.get(0), &e.rules)).collect();
                    (!good.is_empty()).then_some(Some(good))
                };
                for r in v["rows"].as_array().ok_or("no rows")? {
                    let (Some(d), Some(worth)) = (r.get("d").and_then(Value::as_u64), r.get("worth").and_then(Value::as_f64)) else { continue };
                    if (d as u32) < least {
                        continue;
                    }
                    let mix = |k: &str| -> Option<Vec<(RawTurn, f32)>> { r[k].as_array()?.iter().map(|m| Some((RawTurn::from_json(m.get(0), &e.rules), m.get(1)?.as_f64()? as f32))).collect() };
                    add(d as u32, worth, [mix("ours").ok_or("no turns")?, mix("theirs").ok_or("no turns")?], [sure(d, "ours", &lists[0]).or_else(|| asked(d)), sure(d, "theirs", &lists[1])])?;
                }
            }
            if whole && !worths.is_empty() {
                position = Some(serde_json::json!({ "map": e.map.name, "g": v.get("g"), "t": s.tick, "x": x, "worth": worths, "kill": kill, "state": marshal::situation::to_json(e, &s) }).to_string());
            }
            Ok((put, gists))
        })();
        match one {
            Ok((l, gists)) => {
                out.found.extend(l);
                out.gists.extend(gists);
                out.whole.extend(position);
            }
            Err(why) => *out.bad.entry(why).or_default() += 1,
        }
    }
    out
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut take = |name: &str| -> Option<String> {
        let i = args.iter().position(|a| a == name)?;
        args.remove(i);
        Some(args.remove(i))
    };
    let least: u32 = take("--least").map_or(5, |v| v.parse().expect("--least"));
    let threads: usize = take("--threads").map_or(4, |v| v.parse().expect("--threads"));
    let mut positions = take("--positions").map(|p| std::io::BufWriter::new(std::fs::File::create(&p).unwrap_or_else(|e| panic!("{p}: {e}"))));
    let mut games: HashMap<String, PathBuf> = HashMap::new();
    while let Some(dir) = take("--games") {
        for f in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{dir}: {e}")).flatten() {
            if let Some(n) = f.file_name().to_str().and_then(|n| n.strip_suffix(".jsonl")) {
                games.insert(n.to_string(), f.path());
            }
        }
    }
    let mut known: Vec<PathBuf> = Vec::new();
    while let Some(f) = take("--gists") {
        known.push(PathBuf::from(f));
    }
    let mut doubted: HashSet<u128> = HashSet::new();
    let mut doubts: Vec<PathBuf> = Vec::new();
    while let Some(f) = take("--not") {
        doubted.extend(records(Path::new(&f), &all_of(Path::new(&f))).into_iter().map(|a| a.0));
        doubts.push(PathBuf::from(f));
    }
    if args.is_empty() {
        eprintln!("storeadd STORE [--least 5] [--games DIR]... [--threads T] [--positions OUT.jsonl] [--gists FILE]... [--not FILE]... FILE...");
        std::process::exit(2);
    }
    let path = PathBuf::from(args.remove(0));
    let beside = |tail: &str| {
        let mut p = path.as_os_str().to_owned();
        p.push(tail);
        PathBuf::from(p)
    };
    let took_path = beside(".took");
    let had: HashSet<String> = std::fs::read_to_string(&took_path).unwrap_or_default().lines().map(str::to_string).collect();
    let name = |f: &Path| format!("{} {}", f.file_name().unwrap_or_default().to_string_lossy(), std::fs::metadata(f).map(|m| m.len()).unwrap_or(0));
    let mut files: Vec<PathBuf> = args.iter().map(PathBuf::from).filter(|f| !had.contains(&name(f))).collect();
    files.dedup();
    println!("{} files given, {} new", args.len(), files.len());
    let mut all: HashMap<u128, Answer> = HashMap::new();
    if path.exists() {
        assert!(!beside(".log").exists() && !beside(".r1").exists(), "{} is being written by a solver", path.display());
        all.extend(records(&path, &all_of(&path)));
    }
    let start = all.len();
    let mut taken: Vec<String> = Vec::new();
    for f in doubts.iter().filter(|f| !had.contains(&name(f))) {
        for (k, _) in records(f, &all_of(f)) {
            all.remove(&k);
        }
        taken.push(name(f));
    }
    if all.len() < start {
        println!("{} answers taken out", start - all.len());
    }
    let gists_at = gists_path(&path);
    let mut all_gists: HashSet<u64> = gists(&gists_at).expect("cannot read the file of gists").unwrap_or_default().into_iter().collect();
    let maps = Maps { all: MAPS.iter().enumerate().map(|(i, m)| (Engine::shipped(m), i)).collect() };
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<(usize, Read1)>> = Mutex::new(Vec::new());
    let mut faults = 0usize;
    // some files at a time, so that what they hold need not be in memory all at once
    for group in files.chunks(threads * 2) {
        next.store(0, Relaxed);
        std::thread::scope(|sc| {
            for _ in 0..threads {
                sc.spawn(|| loop {
                    let i = next.fetch_add(1, Relaxed);
                    let Some(f) = group.get(i) else { break };
                    let bytes = all_of(f);
                    let r = if bytes.starts_with(b"VSTORE01") {
                        let found = records(f, &bytes);
                        // (a store of a machine's own may have the gists of its positions beside it)
                        let of = gists(&gists_path(f)).unwrap_or_default().unwrap_or_default();
                        Read1 { lines: found.len(), found: found.into_iter().filter(|a| a.1.depth as u32 >= least).collect(), gists: of, ..Default::default() }
                    } else {
                        lines_of(&maps, &bytes, &f.file_name().unwrap_or_default().to_string_lossy(), &games, least, positions.is_some())
                    };
                    done.lock().unwrap().push((i, r));
                });
            }
        });
        let mut got = std::mem::take(&mut *done.lock().unwrap());
        got.sort_by_key(|g| g.0);
        for (i, r) in got {
            if let Some(out) = &mut positions {
                r.whole.iter().for_each(|l| writeln!(out, "{l}").expect("cannot write the positions"));
            }
            let (mut new, mut same, mut other, mut told, mut again) = (0, 0, 0, 0, 0);
            let deep = r.found.iter().fold([0usize; 17], |mut n, a| {
                n[(a.1.depth as usize).min(16)] += 1;
                n
            });
            all_gists.extend(r.gists);
            let again_file = group[i].file_name().is_some_and(|n| n.to_string_lossy().contains("-again"));
            let mut held_back = 0;
            for (k, a) in r.found {
                if !again_file && doubted.contains(&k) {
                    held_back += 1;
                    continue;
                }
                match all.get_mut(&k) {
                    None => {
                        all.insert(k, a);
                        new += 1;
                    }
                    // solved again with a kill counted as winning: that is the answer now
                    Some(b) if a.kill != b.kill => {
                        if a.kill {
                            *b = a;
                            again += 1;
                        }
                    }
                    Some(b) if (b.worth - a.worth).abs() > 0.011 || b.depth != a.depth => {
                        other += 1;
                        if other <= 5 {
                            println!("OTHER WORTH {k:032x}: held {} at {} ticks, {} at {} in {}", b.worth, b.depth, a.worth, a.depth, group[i].display());
                        }
                    }
                    Some(b) => {
                        same += 1;
                        if b.sure == Sure::Unknown && a.sure != Sure::Unknown {
                            *b = a;
                            told += 1;
                        }
                    }
                }
            }
            faults += other;
            if held_back > 0 {
                println!("{}: {held_back} answers held back (--not)", group[i].display());
            }
            let by: Vec<String> = (0..17).filter(|d| deep[*d] > 0).map(|d| format!("{d}: {}", deep[d])).collect();
            println!("{}: {} lines, answers by ticks {{{}}}, new {new}, held already {same} (now with their equals {told}), solved again with the kill rule {again}, other worth {other}, not used {:?}", group[i].display(), r.lines, by.join(", "), r.bad);
            // (a file with lines of no use is read again the next time: its games may be there then)
            if r.bad.is_empty() {
                taken.push(name(&group[i]));
            }
        }
    }
    for f in &known {
        let bytes = all_of(f);
        let lines: Vec<&[u8]> = bytes.split(|b| *b == b'\n').filter(|l| !l.is_empty()).collect();
        let (all, maps) = (&all, &maps);
        let found: Vec<Vec<(u128, u64)>> = std::thread::scope(|sc| {
            let each = lines.chunks(lines.len().div_ceil(threads).max(1)).map(|part| {
                sc.spawn(move || {
                    let wins: Vec<Window> = maps.all.iter().map(|(e, _)| Window::new(e)).collect();
                    let mut out = Vec::new();
                    for l in part {
                        let Ok(v) = serde_json::from_slice::<Value>(l) else { continue };
                        let Ok((e, s)) = maps.of(&v["state"], v["map"].as_str()) else { continue };
                        let win = &wins[maps.all.iter().position(|(o, _)| std::ptr::eq(o, e)).unwrap()];
                        for (d, x) in (least..=TICKS as u32).flat_map(|d| [(d, 0), (d, 1)]) {
                            let k = win.key(&s, x, d).0;
                            if all.contains_key(&k) {
                                out.extend(win.gist(&s, d).map(|g| (k, g)));
                            }
                        }
                    }
                    out
                })
            });
            each.collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect()
        });
        let had = all_gists.len();
        let answers: HashSet<u128> = found.iter().flatten().map(|f| f.0).collect();
        all_gists.extend(found.iter().flatten().map(|f| f.1));
        println!("{}: {} positions, theirs are {} of the answers, {} new gists", f.display(), lines.len(), answers.len(), all_gists.len() - had);
    }
    // (before the store: one that is of no answer yet does no harm, one that is missing does)
    println!("{}: {} gists", gists_at.display(), all_gists.len());
    if !all_gists.is_empty() {
        write_gists(&gists_at, all_gists.into_iter().collect()).expect("cannot write the gists");
    }
    let mut keys: Vec<&u128> = all.keys().collect();
    keys.sort_unstable();
    let whole = beside(".new");
    Store::write_all(&whole, keys.iter().map(|k| (**k, &all[k]))).expect("cannot write the store");
    std::fs::rename(&whole, &path).expect("cannot move the store into place");
    let mut names: Vec<String> = had.into_iter().chain(taken).collect();
    names.sort();
    std::fs::write(&took_path, names.join("\n") + "\n").expect("cannot write the list of files taken");
    let count = |f: &dyn Fn(&Answer) -> bool| all.values().filter(|a| f(a)).count();
    println!(
        "{}: {} answers ({} before), by ticks {}; equals known for {} (every turn as good in {} of them)",
        path.display(), all.len(), start,
        (1..=16).map(|d| (d, count(&|a| a.depth as u32 == d))).filter(|c| c.1 > 0).map(|c| format!("{}: {}", c.0, c.1)).collect::<Vec<_>>().join(", "),
        count(&|a| a.sure != Sure::Unknown), count(&|a| a.sure == Sure::All)
    );
    if faults > 0 {
        println!("{faults} positions with ANOTHER WORTH: one of the solvers behind them is at fault");
        std::process::exit(1);
    }
}
