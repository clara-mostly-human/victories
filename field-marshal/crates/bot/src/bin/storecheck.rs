//! storecheck: does the store give back what was put into it?
//!
//!   storecheck STORE LIST.jsonl[.gz]... [--count N]
//!
//! LIST: joined answers with the whole situation (solver-race/answers-for-nets). For both
//! fighters of each position: the answer is found (unless one can die), with the depth and worth
//! of the list; every turn it names is one the engine carries out; and the position mirrored on
//! the map, and with the seats changed, gives the mirrored turns. Prints the time of a lookup.

use marshal::solved::{Book, Equals, Found};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;
use victris_engine::pvnet::Sym;
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, State};

/// A shot that passes just between two tiles is on the one the engine rounds it to, and its mirror
/// image on the other's: such a position has no mirror image that plays the same.
fn flies_alike(e: &Engine, sym: &Sym, k: usize, s: &State, m: &State) -> bool {
    let (mut s, mut m) = (*s, *m);
    for _ in 0..7 {
        if s.result.is_some() || m.result.is_some() {
            break;
        }
        e.step(&mut s, &[RawTurn::IDLE; 2]);
        e.step(&mut m, &[RawTurn::IDLE; 2]);
        let want = sym.state(k, &s);
        if want.n_projectiles != m.n_projectiles || want.projectiles().iter().zip(m.projectiles()).any(|(a, b)| a.pos != b.pos) || (0..2).any(|i| want.fighters[i].hp != m.fighters[i].hp) {
            return false;
        }
    }
    true
}

fn swapped(s: &State) -> State {
    let mut t = *s;
    t.fighters.swap(0, 1);
    let n = (t.n_projectiles as usize, t.n_areas as usize);
    t.projectiles[..n.0].iter_mut().for_each(|p| p.owner = 1 - p.owner);
    t.areas[..n.1].iter_mut().for_each(|a| a.owner = 1 - a.owner);
    t
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let count: usize = args.iter().position(|a| a == "--count").map_or(usize::MAX, |i| {
        args.remove(i);
        args.remove(i).parse().expect("--count")
    });
    let book = |d: (u32, u32)| Book::open(&args[0], d.0, d.1).expect("the store");
    let (all, one) = (book((5, 7)), [book((5, 5)), book((6, 6)), book((7, 7))]);
    let maps: Vec<(Engine, Sym)> = ["columns-21", "pillars-21", "arena-21"].iter().map(|m| Engine::shipped(m)).map(|e| { let y = Sym::of(&e); (e, y) }).collect();
    let mut crooked = 0;
    let (mut asked, mut found, mut deadly, mut images, mut turns, mut bad) = (0, 0, 0, 0, 0, 0);
    let mut us = Vec::new();
    for path in &args[1..] {
        let text = if path.ends_with(".gz") { std::process::Command::new("gzip").arg("-dc").arg(path).output().expect("gzip").stdout } else { std::fs::read(path).expect("the list") };
        for l in text.split(|b| *b == b'\n').filter(|l| !l.is_empty()).take(count) {
            let v: serde_json::Value = serde_json::from_slice(l).expect("a line");
            let ((e, sym), s) = maps.iter().filter(|m| path.contains(m.0.map.name.trim_end_matches("-21"))).find_map(|m| marshal::situation::from_json(&m.0, &v["state"]).map(|s| (m, s))).expect("a situation of the map in the file's name");
            let us_seat = v["us"].as_u64().unwrap() as usize;
            let mut wrong = |why: String| {
                bad += 1;
                if bad <= 20 {
                    println!("WRONG {} tick {}: {why}", v["game"], s.tick);
                }
            };
            for (d, a) in v["answers"].as_object().unwrap() {
                let Some(b) = d.parse::<usize>().ok().filter(|d| (5..=7).contains(d)).map(|d| &one[d - 5]) else { continue };
                for x in 0..2 {
                    asked += 1;
                    let before = b.left_out.load(Relaxed);
                    let t0 = Instant::now();
                    let got = all.find(e, &s, x);
                    us.push(t0.elapsed().as_secs_f64() * 1e6);
                    let Some(f) = b.find(e, &s, x) else {
                        if b.left_out.load(Relaxed) > before {
                            deadly += 1;
                        } else {
                            wrong(format!("seat {x}, {d} ticks: not found"));
                        }
                        continue;
                    };
                    found += 1;
                    if got.as_ref().is_none_or(|g| g.depth < f.depth) {
                        wrong(format!("seat {x}: held at {d} ticks, but the deepest found is {:?}", got.map(|g| g.depth)));
                    }
                    let want = a["worth"].as_f64().unwrap() * if x == us_seat { 1.0 } else { -1.0 };
                    if (want - f.worth as f64).abs() > 0.002 {
                        wrong(format!("seat {x}, {d} ticks: worth {} on the list, {} in the store", want, f.worth));
                    }
                    for (t, _) in &f.mix {
                        turns += 1;
                        let mut pair = [RawTurn::IDLE; 2];
                        pair[x] = *t;
                        let mut st = s;
                        let mut events = Vec::new();
                        victris_engine::step::step_events(&e.rules, &e.map, &mut st, &pair, &mut events);
                        if s.fighters[x].state == victris_engine::FState::Idle && events.iter().any(|v| matches!(v, victris_engine::events::Event::Rejected { fighter, .. } if *fighter as usize == x + 1)) {
                            wrong(format!("seat {x}, {d} ticks: a turn the engine refuses: {t:?}, from {:?} {} the other at {:?}: {events:?}", s.fighters[x].pos, s.fighters[x].cd_move, s.fighters[1 - x].pos));
                        }
                    }
                    // the same position mirrored, and seen from the other chair
                    for k in 0..4 {
                        if !sym.ok[k] {
                            continue;
                        }
                        for swap in [false, true] {
                            if k == 0 && !swap {
                                continue;
                            }
                            let m = sym.state(k, &s);
                            if !flies_alike(e, sym, k, &s, &m) {
                                crooked += 1;
                                continue;
                            }
                            images += 1;
                            let (m, y) = if swap { (swapped(&m), 1 - x) } else { (m, x) };
                            match b.find(e, &m, y) {
                                Some(g) if same(&f, &g, |t| sym.turn(k, t)) => {}
                                Some(g) => wrong(format!("seat {x}, {d} ticks, image {k}, swapped {swap}: other turns than the mirrored ones: {:?} {:?} {:?} {:?}", f.mix, g.mix, f.equals, g.equals)),
                                None => wrong(format!("seat {x}, {d} ticks, image {k}, swapped {swap}: not found")),
                            }
                        }
                    }
                }
            }
        }
    }
    us.sort_by(f64::total_cmp);
    println!("{asked} asked, {found} found, {deadly} left out because one can die; {images} mirrored or with the seats changed ({crooked} more have a shot that does not mirror), {turns} turns played: {bad} wrong");
    println!("a lookup of 7, 6 and 5 ticks: {:.0} microseconds in the middle, {:.0} at the 99th of 100", us[us.len() / 2], us[us.len() * 99 / 100]);
    std::process::exit((bad > 0) as i32);
}

/// The same answer but for the picture: as sets, since a position that is its own mirror image
/// has two right pictures.
fn same(f: &Found, g: &Found, image: impl Fn(&RawTurn) -> RawTurn) -> bool {
    let has = |l: &[(RawTurn, f32)], t: &(RawTurn, f32)| l.iter().any(|o| o.0 == t.0 && (o.1 - t.1).abs() < 1e-3);
    let equal = match (&f.equals, &g.equals) {
        (Equals::These(a), Equals::These(b)) => a.len() == b.len() && a.iter().all(|t| b.contains(&image(t))),
        (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b),
    };
    // (a position like its own mirror image has two right pictures: then either turn will do)
    if let (Equals::These(l), 1, 1) = (&g.equals, f.mix.len(), g.mix.len()) {
        if l.contains(&image(&f.mix[0].0)) {
            return f.worth == g.worth && equal;
        }
    }
    f.worth == g.worth && f.mix.len() == g.mix.len() && f.mix.iter().all(|m| has(&g.mix, &(image(&m.0), m.1))) && equal
}
