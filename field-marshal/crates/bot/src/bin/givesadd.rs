//! givesadd: puts what each move gives up beside the solved positions into one file for `marshal::laidon`.
//!
//!   givesadd STORE.gives [--least 5] [--positions FILE.jsonl]... [--games DIR]... FILE...
//!
//! FILE: lines of answers with `values` rows (`grow3 --values 12`; .jsonl or .jsonl.gz), or what bots and fills worked out
//! (`marshal::worked`, .work or .work.gz: a `Said::Gives` with the worth beside it). A line without its position (`state`) is
//! looked up by game and tick among the --positions files (those given to `grow3 --situations`), then in the games of the --games
//! folders, without its shots where the line says `no_shots`.
//! A move that gives up the most that was asked for or more is kept as that much. Of two for one position the one worked out over
//! more ticks stays. A file taken once is not read again (STORE.gives.took). The file is written beside itself and moved into place.

use marshal::laidon::{both, Give, Gives};
use marshal::store::{Answer, Store, Sure, RECORD, VERSION};
use marshal::window::Window;
use marshal::worked::{gives, read, Said};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use victris_engine::replay::parse_replay;
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, State};

fn bytes(p: &Path) -> std::io::Result<Vec<u8>> {
    if p.extension().is_some_and(|x| x == "gz") {
        let out = std::process::Command::new("gzip").arg("-dc").arg(p).output()?;
        return if out.status.success() { Ok(out.stdout) } else { Err(std::io::Error::other("cannot be unpacked")) };
    }
    std::fs::read(p)
}

fn lines(b: &[u8]) -> impl Iterator<Item = Value> + '_ {
    b.split(|c| *c == b'\n').filter_map(|l| serde_json::from_slice(l).ok())
}

/// All answers of a file as `Store::write_all` writes it. None: not such a file, or of another version.
fn whole(b: &[u8]) -> Option<BTreeMap<u128, Answer>> {
    if b.get(..8)? != b"VSTORE01" || b.get(8..12)? != (RECORD as u32).to_le_bytes() || b.get(12..16)? != VERSION.to_le_bytes() {
        return None;
    }
    let mut all = BTreeMap::new();
    // (the further records of an answer come right after its first)
    let mut open: Option<(u128, Answer)> = None;
    for r in b[16..].chunks_exact(RECORD) {
        let (a, more) = Answer::read(r);
        match &mut open {
            Some((_, first)) => first.moves.extend(a.moves),
            None => open = Some((u128::from_be_bytes(r[..16].try_into().ok()?), a)),
        }
        if !more {
            all.extend(open.take());
        }
    }
    Some(all)
}

/// A position's name in a list: its game and tick.
fn name(g: Option<&Value>, tick: Option<&Value>) -> Option<(String, i64)> {
    Some((g?.as_str()?.to_string(), tick?.as_i64()?))
}

/// The game's position at each tick.
fn played(path: &Path, engines: &[&'static Engine]) -> Option<(usize, Vec<State>)> {
    let r = parse_replay(&std::fs::read_to_string(path).ok()?).ok()?;
    let i = engines.iter().position(|e| e.map.name == r.engine.map.name && e.rules.hash == r.engine.rules.hash && e.rules.legacy_pickups == r.engine.rules.legacy_pickups)?;
    let mut s = r.engine.new_match(r.seed);
    let mut all = vec![s];
    for t in r.ticks.iter() {
        if s.result.is_some() {
            break;
        }
        r.engine.step(&mut s, &t.turns);
        all.push(s);
    }
    Some((i, all))
}

/// The bare turn with move `m`, by the place of `shotmask::costs`.
fn bare(m: usize) -> RawTurn {
    match m {
        0 => RawTurn::IDLE,
        1..=8 => RawTurn::step(m as u8 - 1),
        _ => RawTurn::dash(m as u8 - 9),
    }
}

/// One fighter's entries of a `values` row over `depth` ticks.
fn side(l: &Value, depth: u32, worth: f32) -> Option<Gives> {
    let mut all = Vec::new();
    for (m, v) in l.as_array()?.iter().enumerate() {
        let Some(v) = v.as_array() else { continue };
        let (Some(d), Some(hp)) = (v.first().and_then(Value::as_u64), v.get(1).and_then(Value::as_f64)) else { continue };
        let turn = v.get(2).and_then(Value::as_u64).map_or(bare(m), |c| RawTurn::unpack(c as u32));
        all.push(Give { turn, hp: hp as f32, fewer: depth.checked_sub(d as u32)? });
    }
    (!all.is_empty()).then_some(Gives { depth, worth, all })
}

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
    let least: u32 = opt("--least").last().map_or(5, |v| v.parse().expect("--least TICKS"));
    let known = opt("--positions");
    let games: HashMap<String, PathBuf> = opt("--games")
        .iter()
        .flat_map(|d| std::fs::read_dir(d).expect("--games").flatten())
        .filter_map(|f| Some((f.path().file_stem()?.to_str()?.to_string(), f.path())))
        .collect();
    let mut met: HashMap<String, Option<(usize, Vec<State>)>> = HashMap::new();
    let to = PathBuf::from(args.remove(0));
    let took_file = PathBuf::from(format!("{}.took", to.display()));
    let mut took: HashSet<String> = std::fs::read_to_string(&took_file).unwrap_or_default().lines().map(str::to_string).collect();
    let engines: Vec<&'static Engine> = ["columns-21", "pillars-21", "arena-21"].iter().map(|m| &*Box::leak(Box::new(Engine::shipped(m)))).collect();
    let windows: Vec<Window> = engines.iter().map(|e| Window::new(e)).collect();
    let mut at: HashMap<(String, i64), Value> = HashMap::new();
    for f in &known {
        for v in lines(&bytes(Path::new(f)).expect("--positions")) {
            if let Some(n) = name(v.get("g"), v["state"].get("tick")) {
                at.insert(n, v);
            }
        }
    }
    let mut all: BTreeMap<u128, Answer> = BTreeMap::new();
    if to.exists() {
        all = whole(&bytes(&to).expect("the old one")).unwrap_or_else(|| panic!("{}: not a store of this version", to.display()));
    }
    let before = all.len();
    // (a move that is missing counts like one worked out over still fewer)
    let fewer = |a: &Answer| a.moves.iter().map(|m| gives((m.1 * 65535.0).round()).1).sum::<u32>() + 4 * (17 - a.moves.len() as u32);
    let mut put = |k: u128, a: Answer| {
        if all.get(&k).is_none_or(|was| fewer(&a) < fewer(was)) {
            all.insert(k, a);
        }
    };
    let (mut files, mut used, mut lost) = (0, 0usize, 0usize);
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
        if let Some((_, l)) = read(&b) {
            let worths: HashMap<u128, (u128, f32)> = l.iter().filter(|r| r.said == Said::Worth).map(|r| (r.key, (r.other.0, r.v))).collect();
            for r in l.iter().filter(|r| r.said == Said::Gives && r.ticks as u32 >= least) {
                let Some((other, v)) = worths.get(&r.key) else {
                    lost += 1;
                    continue;
                };
                used += 1;
                for (z, k) in [r.key, *other].into_iter().enumerate().filter(|k| !r.mix[k.0].is_empty()) {
                    let mut moves: Vec<(u32, f32)> = r.mix[z].iter().map(|m| (m.0, m.1 / 65535.0)).collect();
                    moves.sort_by(|a, b| gives((a.1 * 65535.0).round()).0.total_cmp(&gives((b.1 * 65535.0).round()).0));
                    moves.truncate(marshal::store::MOVES * marshal::store::PARTS);
                    put(k, Answer { depth: r.ticks, worth: if z == 0 { *v } else { -*v }, moves, cut: false, sure: Sure::Unknown, kill: true });
                }
            }
        } else {
            for v in lines(&b) {
                let Some(r) = v["rows"].as_array().and_then(|r| r.iter().find(|r| r.get("values").is_some())) else { continue };
                let depth = r["values"].as_u64().unwrap_or(0) as u32;
                if depth < least {
                    continue;
                }
                let its = name(v.get("g"), v["real_turn"].get("tick"));
                let of = v.get("state").is_some().then_some(&v).or_else(|| at.get(its.as_ref()?));
                let of = match of {
                    Some(q) => (|| {
                        let i = engines.iter().position(|e| Some(e.map.name.as_str()) == q["map"].as_str())?;
                        Some((i, marshal::situation::from_json(engines[i], &q["state"])?, q.get("x")))
                    })(),
                    None => its.and_then(|(g, t)| {
                        let (i, all) = met.entry(g.clone()).or_insert_with(|| played(games.get(&g)?, &engines)).as_ref()?;
                        let mut s = *all.get(t as usize).filter(|s| s.tick as i64 == t)?;
                        if v.get("no_shots").and_then(Value::as_bool) == Some(true) {
                            s.n_projectiles = 0;
                        }
                        Some((*i, s, v.get("x")))
                    }),
                };
                let got = of.and_then(|(i, s, x)| {
                    let x = x.and_then(Value::as_u64).unwrap_or(0) as usize;
                    let worth = v["rows"].as_array()?.iter().find(|r| r["d"].as_u64() == Some(depth as u64))?["worth"].as_f64()? as f32;
                    let (us, them) = (side(&r["ours"], depth, worth)?, side(&r["theirs"], depth, -worth)?);
                    Some(both(&windows[i], &s, if x == 0 { [&us, &them] } else { [&them, &us] }))
                });
                let Some(got) = got else {
                    lost += 1;
                    continue;
                };
                used += 1;
                got.into_iter().flatten().for_each(|(k, a)| put(k, a));
            }
        }
        took.insert(n);
        files += 1;
    }
    let part = PathBuf::from(format!("{}.new", to.display()));
    Store::write_all(&part, all.iter().map(|(k, a)| (*k, a))).expect("written");
    std::fs::rename(&part, &to).expect("moved into place");
    let mut names: Vec<&String> = took.iter().collect();
    names.sort();
    std::fs::write(&took_file, names.iter().map(|n| format!("{n}\n")).collect::<String>()).expect("the names of the files taken");
    println!("{files} files, {used} positions used, {lost} without their position or worth; {before} fighters' answers before, {} now", all.len());
}
