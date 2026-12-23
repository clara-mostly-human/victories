//! used PACK TABLE HOT LIST NAME [--every K] [--ways HABITS]: what using a weapon brought in real games, beside keeping it.
//!
//! For the turns of the bots whose name starts with NAME in sight of the other, free to move, both alive and no setup of 5 hp and up on for either:
//! a line with whether gun, push and frost were ready and which was used, how far apart the two stand, what the table says of the
//! position to both, what the weapons bring there a tick on average, the power-ups, and the hp dealt and taken in the next 6, 12 and 24 ticks.
//! --ways: behind it what the live turn says we and they get after the move that was made, with no weapon, gun, push and frost, and after the
//! best way there is (HABITS with "mean").

use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::crossing::{onepass::{hot::Hot, settled::{Running, Settled}, OnePass, Paid, Worths}, Crossing};
use victris_engine::habits::{marks, odds, Part};
use victris_engine::stayout::go_of;
use victris_engine::geom::chebyshev;
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::wait_of;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::setupbook::{waits, weapons};
use victris_engine::setuppack::Pack;
use victris_engine::tactics::attack_of;
use victris_engine::Engine;

const AFTER: [usize; 3] = [6, 12, 24];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let every = args.windows(2).find(|a| a[0] == "--every").map_or(1, |a| a[1].parse::<i32>().unwrap());
    let e = Engine::shipped("columns-21");
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[0]).unwrap()).unwrap();
    let m = Facts::of(&e).m;
    let (n, w) = (m.tiles.len(), m.n_waits());
    let one = m.homes.len() * n * w * w;
    let tables = std::fs::read(&args[1]).unwrap();
    let table = Worths::read(&tables[..5 * one], one).unwrap().swap_remove(0);
    let raw = std::fs::read(&args[2]).unwrap();
    let hot = Hot::read(&e, m, &raw).unwrap();
    let kinds = weapons(&e);
    let habits: Option<serde_json::Value> = args.windows(2).find(|a| a[0] == "--ways").map(|a| serde_json::from_str(&std::fs::read_to_string(&a[1]).unwrap()).unwrap());
    let weights = |k: &str| -> Vec<f32> { habits.as_ref().map_or(Vec::new(), |h| serde_json::from_value(h["weights"][k].clone()).unwrap()) };
    let now = weights("all, now");
    let c = habits.as_ref().map(|_| { let mut c = Crossing::new(&e, Facts::of(&e), &pack, weights("weapons, now")); c.real = 6; c });
    let o = c.as_ref().map(|c| {
        let mut o = OnePass::new(&e, c, Hot::read(&e, c.m, &raw).unwrap());
        let habits = habits.as_ref().unwrap();
        o.paid = habits.get("paid").map_or(o.paid, |p| Paid::read(p).unwrap());
        o.settled = Settled::read(&tables, one, serde_json::from_value(habits["mean"].clone()).unwrap(), habits.get("running").map(|r| Running::read(r).unwrap())).unwrap();
        o
    });
    let list = std::fs::read_to_string(&args[3]).unwrap();
    let (files, next, out) = (list.lines().collect::<Vec<_>>(), AtomicUsize::new(0), Mutex::new(std::io::BufWriter::new(std::io::stdout())));
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| while let Some(path) = files.get(next.fetch_add(1, Relaxed)) {
                let Ok(text) = std::fs::read_to_string(path) else { continue };
                let head: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
                let Some(x) = (0..2).find(|i| head["bots"][*i]["name"].as_str().is_some_and(|n| n.starts_with(&args[4]))) else { continue };
                let Ok(r) = parse_replay(&text) else { continue };
                if r.engine.rules.hash != e.rules.hash {
                    continue;
                }
                let mut s = r.engine.new_match(r.seed);
                let mut states = vec![s];
                for t in &r.ticks {
                    if s.result.is_some() {
                        break;
                    }
                    e.step(&mut s, &t.turns);
                    states.push(s);
                }
                // hp lost up to each state (heals not counted)
                let mut lost = vec![[0; 2]];
                for p in states.windows(2) {
                    let was = *lost.last().unwrap();
                    lost.push([0, 1].map(|i: usize| was[i] + (p[0].fighters[i].hp - p[1].fighters[i].hp).max(0)));
                }
                let mut lines = String::new();
                for (k, s) in states.iter().enumerate().take(states.len() - 1) {
                    let (us, them) = (&s.fighters[x], &s.fighters[1 - x]);
                    if s.tick % every != 0 || !can_see(&e.rules, &e.map, us.pos, them.pos) || pack.on(s, x).is_some() || pack.on(s, 1 - x).is_some() {
                        continue;
                    }
                    let ways = [wait_of(s, x), wait_of(s, 1 - x)].map(|w| m.waits.iter().position(|v| *v == w));
                    let ([Some(wa), Some(wb)], (mine, power)) = (ways, waits(s, x, &kinds)) else { continue };
                    if m.waits[wa].held > 0 {
                        continue;
                    }
                    let (a, b) = (m.tile_at(us.pos), m.tile_at(them.pos));
                    let (home, mirror) = m.home_of(a);
                    let at = ((m.homes.binary_search(&home).unwrap() * w + wa) * w + wb) * n + m.place(m.image(b, mirror));
                    let used = attack_of(&r.ticks[k].turns[x]).and_then(|a| kinds.iter().position(|q| *q == a)).map_or(-1, |q| q as i32);
                    let ready = [0, 1, 2].map(|q| (mine[3 + q] == 0) as u8);
                    let rate = [hot.mean(0, (m.place(a) * n + m.place(b)) * w + wb), hot.mean(1, (m.place(b) * n + m.place(a)) * w + wa)];
                    let after = AFTER.map(|d| lost[(k + d).min(lost.len() - 1)]);
                    lines += &format!("{}\t{}\t{}\t{}\t{used}\t{}\t{:.2}\t{:.2}\t{:.3}\t{:.3}\t{}\t{}", path.rsplit('/').next().unwrap(), ready[0], ready[1], ready[2], chebyshev(us.pos, them.pos), table.ours[at] as f32 / 512.0, table.theirs[at] as f32 / 512.0, rate[0], rate[1], (power > 0) as u8, (them.power_until >= s.tick) as u8);
                    for (now, then) in after.iter().map(|a| (lost[k], a)) {
                        lines += &format!("\t{}\t{}", then[1 - x] - now[1 - x], then[x] - now[x]);
                    }
                    if let Some(o) = &o {
                        let [habit, replies] = [x, 1 - x].map(|i| -> Vec<(usize, f32)> {
                            let moves = marks(o.c.facts, &e, s, i, s.fighters[1 - i].pos, Part::All);
                            moves.iter().map(|m| m.0).zip(odds(&now, &moves)).collect()
                        });
                        let (ways, go) = (o.ways(&e, s, x, &replies, &habit, 1), go_of(&r.ticks[k].turns[x]));
                        for attack in [None, Some(kinds[0]), Some(kinds[1]), Some(kinds[2])] {
                            let way = ways.iter().find(|w| (w.go, w.attack) == (go, attack));
                            lines += &way.map_or("\tnan\tnan".into(), |w| format!("\t{:.2}\t{:.2}", w.ours, w.theirs));
                        }
                        let best = ways.iter().max_by(|a, b| (a.ours - a.theirs).total_cmp(&(b.ours - b.theirs))).unwrap();
                        lines += &format!("\t{:.2}\t{:.2}", best.ours, best.theirs);
                    }
                    lines += "\n";
                }
                out.lock().unwrap().write_all(lines.as_bytes()).unwrap();
            });
        }
    });
}
