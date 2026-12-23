//! hidmeet LIST DIR: what comes of the moment two fighters come into each other's sight again, by how each comes into it. A line for each such tick and
//! side: game and side, its name and the other's, tick, turns they had not seen each other, tiles between them, and of it and of the other: hp, waits of gun,
//! frost, repulsor, dash and step, ticks of the power-up left, and whether its last move brought them into sight (it would not have without); then its hp
//! less the other's won in 5, 10 and 20 ticks.
//! --pads instead: a line for each power pad taken: game, who took it, tick, turns they had not seen each other, its hp less the other's then and what
//! that had become 10, 20, 40, 60, 80 and 100 ticks later (to the end of the game if that comes first).

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use victris_engine::geom::chebyshev;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::state::State;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let list: Vec<String> = std::fs::read_to_string(&args[0]).unwrap().lines().map(|l| l.split('\t').next().unwrap().to_string()).collect();
    let pads = args.iter().any(|a| a == "--pads");
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..3 {
            sc.spawn(|| loop {
                let Some(id) = list.get(next.fetch_add(1, Relaxed)) else { return };
                let Some(r) = std::fs::read_to_string(format!("{}/{id}.jsonl", args[1])).ok().and_then(|t| parse_replay(&t).ok()) else { continue };
                let e = &r.engine;
                let mut boards = vec![e.new_match(r.seed)];
                for t in &r.ticks {
                    let mut s = *boards.last().unwrap();
                    if s.result.is_some() {
                        break;
                    }
                    e.step(&mut s, &t.turns);
                    boards.push(s);
                }
                let sees = |s: &State| can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
                let ahead = |k: usize| { let f = &boards[k.min(boards.len() - 1)].fighters; f[0].hp - f[1].hp };
                let (mut since, mut out) = (0, String::new());
                if pads {
                    for k in 1..boards.len() {
                        since = if sees(&boards[k - 1]) { 0 } else { since + 1 };
                        for i in 0..2 {
                            if boards[k].fighters[i].power_until <= boards[k - 1].fighters[i].power_until || boards[k].fighters[i].power_until <= boards[k].tick {
                                continue;
                            }
                            let own = |k: usize| if i == 0 { ahead(k) } else { -ahead(k) };
                            out += &format!("{id}\t{}\t{k}\t{since}\t{}{}\n", r.bots[i], own(k), [10, 20, 40, 60, 80, 100].map(|n| format!("\t{}", own(k + n) - own(k))).join(""));
                        }
                    }
                    print!("{out}");
                    continue;
                }
                for k in 1..boards.len() {
                    if !sees(&boards[k - 1]) {
                        since += 1;
                    }
                    if !sees(&boards[k]) || since == 0 {
                        continue;
                    }
                    let (was, now) = (&boards[k - 1].fighters, &boards[k].fighters);
                    let came = [5, 10, 20].map(|n| ahead(k + n) - ahead(k));
                    for i in 0..2 {
                        out += &format!("{id}-{i}\t{}\t{}\t{k}\t{since}\t{}", r.bots[i], r.bots[1 - i], chebyshev(now[0].pos, now[1].pos));
                        for j in [i, 1 - i] {
                            let f = &now[j];
                            let brought = !can_see(&e.rules, &e.map, was[j].pos, now[1 - j].pos);
                            out += &format!("\t{}\t{}\t{}\t{}\t{}", f.hp, f.cd_attack[..3].iter().map(|x| x.to_string()).collect::<Vec<_>>().join("\t"), f.cd_dash, f.cd_move, if f.power_until > boards[k].tick { f.power_until - boards[k].tick } else { 0 });
                            out += &format!("\t{}", brought as u8);
                        }
                        out += &came.map(|c| format!("\t{}", if i == 0 { c } else { -c })).join("");
                        out.push('\n');
                    }
                    since = 0;
                }
                print!("{out}");
            });
        }
    });
}
