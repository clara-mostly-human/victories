//! follow MAP PACK GAMES [--them NAME] [--ticks 12]: what each side then took off the other in the next ticks of real games, by where the two stood
//! and how long the other's dash still took, split by what brought it: gun, push (with its wall hit) or frost; fired while in a
//! setup of one's own, else while the other stood in one's frost, was stunned, or neither. Both at 70 hp or more, nobody
//! powered, no setup under way and both feet as the movement map knows them when the count begins. Also how often a frost is on
//! the ground or thrown in the first three of these ticks.

use std::collections::HashMap;
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::movemap::{wait_of, MoveMap};
use victris_engine::replay::parse_replay;
use victris_engine::setupbook::{waits, weapons};
use victris_engine::setuppack::Pack;
use victris_engine::state::FState;
use victris_engine::Engine;

/// 3 weapons x (setup, in the frost, stunned, neither)
const KINDS: usize = 12;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let word = |n: &str| args.iter().position(|a| a == n).map(|i| args[i + 1].clone());
    let them = word("--them").unwrap_or("songbird".into());
    let ahead: usize = word("--ticks").map_or(12, |x| x.parse().unwrap());
    let e = Engine::shipped(&args[0]);
    let m = MoveMap::new(&e, |_| true);
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[1]).unwrap()).unwrap();
    let kinds = weapons(&e);
    let mut files: Vec<_> = std::fs::read_dir(&args[2]).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect();
    files.sort();
    // [who shoots: ours, theirs][how far][the other's dash][frost ready or not] -> count, frost thrown soon, hp by kind
    let mut sums = vec![[[[[0f64; 5 + KINDS]; 3]; 5]; 4]; 2];
    let mut events = Vec::new();
    for f in files {
        let Ok(r) = parse_replay(&std::fs::read_to_string(&f).unwrap()) else { continue };
        if r.engine.map.name != e.map.name || r.ticks.len() < 20 {
            continue;
        }
        let who = [0, 1].map(|i| r.bots[i].starts_with(&them) as usize);
        if who[0] == who[1] {
            continue;
        }
        let mut s = r.engine.new_match(r.seed);
        let mut until = [-1i32; 2];
        // (how the other stood when it was fired, and when that was)
        let mut shots: HashMap<u32, (usize, usize)> = HashMap::new();
        let mut thrown = [(0usize, 0usize); 2];
        // by tick: what a count that begins here is filed under (for each shooter), hp by shooter and kind, whether each threw a frost
        let mut line: Vec<(Option<[(usize, usize, usize); 2]>, Vec<(usize, usize, f64, usize)>, [bool; 2], [usize; 2])> = Vec::new();
        for turn in &r.ticks {
            let feet = [0, 1].map(|i| { let w = wait_of(&s, i); m.waits.iter().position(|x| *x == w) });
            let arms = [0, 1].map(|i| waits(&s, i, &kinds));
            let calm = (0..2).all(|i| s.tick > until[i]);
            // (a setup that begins: 1 there with every weapon ready too, 2 only because one waits)
            let mut begun = [0; 2];
            for i in 0..2 {
                if let Some(on) = pack.on(&s, i).filter(|on| feet[i].is_some() && pack.win(*on).net > 0.0) {
                    if s.tick > until[i] {
                        let (x, y) = (feet[i].unwrap(), feet[1 - i]);
                        let ask = y.map(|y| victris_movegpu::asks(&m, [victris_movegpu::Arms::default(); 2], x, y));
                        let at = [0, 1].map(|i| m.tile_at(s.fighters[i].pos) as usize);
                        begun[i] = if ask.is_some_and(|a| pack.best(at[i], at[1 - i], a[0]).is_some_and(|on| pack.win(on).net > 0.0)) { 1 } else { 2 };
                    }
                    until[i] = until[i].max(s.tick + pack.win(on).ticks as i32);
                }
            }
            let calm = calm && (0..2).all(|i| s.tick > until[i]);
            let how = [0, 1].map(|i| {
                let o = &s.fighters[1 - i];
                if s.tick <= until[i] { 0 }
                else if s.areas().iter().any(|b| b.owner as usize == i && s.tick > b.launched_tick && r.engine.map.in_blast(b.pos, b.radius, o.pos)) { 1 }
                else if o.state != FState::Idle { 2 }
                else { 3 }
            });
            let d = chebyshev(s.fighters[0].pos, s.fighters[1].pos);
            let key = if let ([Some(a), Some(b)], true, true) = (feet, calm, d > 0 && (0..2).all(|i| s.fighters[i].hp >= 70 && arms[i].1 == 0)) {
                let far = match d { 1 | 2 => 0, 3 | 4 => 1, 5..=7 => 2, _ => 3 };
                Some([0, 1].map(|i| {
                    let dash = m.waits[[b, a][i]].dash;
                    (far, match dash { 0 => 0, 1..=3 => 1, 4..=6 => 2, 7..=9 => 3, _ => 4 }, (arms[i].0[5] <= 1) as usize)
                }))
            } else {
                None
            };
            let now = line.len();
            let mut hp: Vec<(usize, usize, f64, usize)> = Vec::new();
            let mut threw = [false; 2];
            r.engine.step_events(&mut s, &turn.turns, &mut events);
            for x in &events {
                match x {
                    Event::ProjectileSpawn { owner, projectile, .. } => { shots.insert(*projectile, (how[*owner as usize - 1], now)); }
                    Event::ProjectileEnd { projectile, reason: "hit", .. } => if let Some(h) = shots.remove(projectile) {
                        // (its hit came just before it)
                        let last = hp.iter_mut().rev().find(|x| x.1 < 4).unwrap();
                        (last.1, last.3) = h;
                    },
                    Event::AreaSpawn { owner, .. } => { let i = *owner as usize - 1; thrown[i] = (how[i], now); threw[i] = true; }
                    _ => {}
                }
                match x {
                    Event::Hit { attacker, attack, damage, .. } => {
                        let (i, k) = (*attacker as usize - 1, kinds.iter().position(|k| *k == *attack as usize).unwrap());
                        let (h, fired) = if k == 2 { thrown[i] } else { (how[i], now) };
                        hp.push((i, k * 4 + h, *damage as f64, fired));
                    }
                    Event::WallSlam { attacker, damage, .. } => { let i = *attacker as usize - 1; hp.push((i, 4 + how[i], *damage as f64, now)) }
                    _ => {}
                }
            }
            line.push((key, hp, threw, begun));
        }
        for t in 0..line.len() {
            let Some(key) = line[t].0 else { continue };
            for i in 0..2 {
                let (far, dash, ready) = key[i];
                for ready in [ready, 2] {
                let c = &mut sums[who[i]][far][dash][ready];
                c[0] += 1.0;
                c[1] += line[t..line.len().min(t + 3)].iter().any(|x| x.2[i]) as u8 as f64;
                for (k, x) in line[t..line.len().min(t + ahead)].iter().enumerate() {
                    for (_, z, hp, fired) in x.1.iter().filter(|h| h.0 == i) { c[if *fired < t { 4 + KINDS } else { 2 + z }] += 0.98f64.powi(k as i32) * hp }
                    if x.3[i] > 0 { c[1 + KINDS + x.3[i]] += 1.0 }
                }
                }
            }
        }
    }
    println!("{}: hp in the next {ahead} ticks by gun, push, frost; each: in a setup / the other in the frost / stunned / neither", args[0]);
    for q in 0..2 {
        for far in 0..4 {
            for dash in 0..5 {
                for ready in 0..3 {
                    let c = sums[q][far][dash][ready];
                    let n = c[0].max(1.0);
                    let part = |k: usize| (0..4).map(|h| format!("{:.2}", c[2 + 4 * k + h] / n)).collect::<Vec<_>>().join(" / ");
                    println!("  by {} {:<8} dash back in {:<8} frost {}: {:>6} ticks, a frost thrown in 3 ticks {:.2}; {:5.2} hp, {:.2} by what was in the air already; else gun {}; push {}; frost {}; setups begun {:.2} ready, {:.2} waiting", ["us", "songbird"][q], ["1 to 2", "3 to 4", "5 to 7", "8 and on"][far], ["0", "1 to 3", "4 to 6", "7 to 9", "10, 11"][dash],
                        ["waits", "ready", "either"][ready], c[0], c[1] / n, (c[2..2 + KINDS].iter().sum::<f64>() + c[4 + KINDS]) / n, c[4 + KINDS] / n, part(0), part(1), part(2), c[2 + KINDS] / n, c[3 + KINDS] / n);
                }
            }
        }
    }
}
