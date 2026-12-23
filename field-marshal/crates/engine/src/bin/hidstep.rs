//! hidstep LIST DIR WEIGHTS.f32 WORTH [--who NAME] [--map MAP]: how the other moves out of sight, beside what the picture says and what each move brings it. A line for each
//! turn neither saw the other: game, tick, turns out of sight, ours and their hp, whose power-up (0 nobody's, 1 ours, 2 theirs), the wait of our dash and of
//! theirs, tiles between us, the move it made, how likely the picture says its tile is and how many tiles it says are likelier, how the two stand
//! (`Unseen::stand`), and for each it could make: number, chance by habit, what it brings it in hp by the settled tables (`WORTH`,
//! `hidworth --pack-even`; -: 0) over where it thinks we are, tiles between us after it, and whether it is in our sight there.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use victris_engine::geom::chebyshev;
use victris_engine::movemap::facts::Facts;
use victris_engine::observe::View;
use victris_engine::replay::parse_replay;
use victris_engine::stayout::go_of;
use victris_engine::stillworth::Worth;
use victris_engine::unseen::{Tables, Unseen};
use victris_engine::Engine;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let who = args.windows(2).find(|a| a[0] == "--who").map_or("songbirdx_com".to_string(), |a| a[1].clone());
    let e = Engine::shipped(args.windows(2).find(|a| a[0] == "--map").map_or("columns-21", |a| &a[1]));
    let facts = &Facts::of_feet(&e);
    let w: Vec<f32> = std::fs::read(&args[2]).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    let t = Tables::new(&e, facts, w);
    let worth = (args[3] != "-").then(|| Worth::unpacked(t.m, &std::fs::read(&args[3]).unwrap()).unwrap());
    let list: Vec<String> = std::fs::read_to_string(&args[0]).unwrap().lines().map(|l| l.split('\t').next().unwrap().to_string()).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..3 {
            sc.spawn(|| loop {
                let Some(id) = list.get(next.fetch_add(1, Relaxed)) else { return };
                let Some(r) = std::fs::read_to_string(format!("{}/{id}.jsonl", args[1])).ok().and_then(|t| parse_replay(&t).ok()) else { continue };
                for i in (0..2).filter(|i| r.bots[1 - i].starts_with(&who)) {
                    let mut s = r.engine.new_match(r.seed);
                    let mut u = Unseen::new(&t);
                    let (mut out, mut ev, mut since) = (String::new(), Vec::new(), 0);
                    for (k, turn) in r.ticks.iter().enumerate() {
                        if s.result.is_some() {
                            break;
                        }
                        let v = View::from_state(&e, &s, i);
                        u.told(&v);
                        since = if v.enemy.is_none() { since + 1 } else { 0 };
                        let f = [&s.fighters[i], &s.fighters[1 - i]];
                        // (stunned, or slowed: no turn of its own)
                        let wait = t.m.waits.iter().position(|w| w.step == f[1].cd_move && w.dash == f[1].cd_dash && (w.held > 0) == (f[1].state != victris_engine::FState::Idle));
                        if let Some(wait) = wait.filter(|x| since > 0 && t.m.waits[*x].held == 0) {
                            let [a, b] = f.map(|f| t.m.place(t.m.tile_at(f.pos)));
                            let left = f.map(|f| if f.power_until > s.tick { f.power_until - s.tick } else { 0 });
                            let odds = u.their_odds();
                            let moves = u.their_moves(&odds, b, wait);
                            let there = &u.next()[1][0].0;
                            let made = Some(go_of(&turn.turns[1 - i])).filter(|g| moves[*g].is_some()).unwrap_or(0);
                            let far = |x: usize| chebyshev(t.m.tile(t.m.tiles[x]), t.m.tile(t.m.tiles[a]));
                            if moves.iter().flatten().count() > 1 {
                                out += &format!("{id}-{i}\t{k}\t{since}\t{}\t{}\t{}\t{}\t{}\t{}\t{made}", f[0].hp, f[1].hp, if left[0] > 0 { 1 } else if left[1] > 0 { 2 } else { 0 }, f[0].cd_dash, f[1].cd_dash, far(b));
                                let guess = u.them.tiles(t.w);
                                out += &format!("\t{:.5}\t{}\t{}", guess[b], guess.iter().filter(|p| **p > guess[b]).count(), u.stand().map(|x| x.to_string()).join(","));
                                for (g, x) in moves.iter().enumerate() {
                                    let Some((p, to, then)) = x else { continue };
                                    let brings = worth.as_ref().map_or(0.0, |w| w.over(*to, *then, there, [left[1] - 1, left[0] - 1]));
                                    out += &format!("\t{g},{p:.5},{brings:.3},{},{}", far(*to), t.sees[*to][a] as u8);
                                }
                                out.push('\n');
                            }
                        }
                        e.step_events(&mut s, &turn.turns, &mut ev);
                    }
                    print!("{out}");
                }
            });
        }
    });
}
