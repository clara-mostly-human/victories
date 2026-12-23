//! rates3 MAP PACK AIMS HABITS HABITS2 GAMES OUT [--them NAME] [--all] [--waiting]
//!
//! What gun, push (with its wall hit) and frost really bring outside the setups of PACK, each for itself, in recorded games
//! against NAME (songbird): hp a tick (without a power-up) for a tick in which that weapon is ready, by where the two stand and
//! what the other's feet wait for; for the others (HABITS2: how they move) and for NAME (HABITS). From half of the games, the
//! other half is the check. Also what comes after a setup is started.
//!
//! OUT.f32: ours (whoever isn't NAME) then theirs; of each gun, push, frost; [shooter's tile][other's tile][other's wait].
//! With --frost FILE (the frost setups, a line of JSON a kind) a frost thrown at another whose dash is 7 or more ticks away is
//! counted by what the solver says it adds there, where the file has the place. With --follow what gun and push take off one
//! slowed by a frost goes to where that frost was thrown.
//! With --nets what such a setup brings there more or less than on average is part of OUT-mean.f32.
//! With --waiting OUT-waiting.f32, in the same order: how often in a tick a setup is on that would not be with every weapon ready.
//! OUT-used.f32: the same, the share of these ready ticks in which it was used.
//! OUT-mean.f32: ours then theirs, all three together as they are ready on average. OUT.json: the counts behind them.

use serde_json::json;
use std::collections::HashMap;
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::habits::Odds;
use victris_engine::movemap::{position, wait_of, MoveMap, Wait, GOS};
use victris_engine::replay::parse_replay;
use victris_engine::setupbook::{waits, weapons};
use victris_engine::setuppack::Pack;
use victris_engine::stayout::go_of;
use victris_engine::turn::{AttackIn, RawTurn};
use victris_engine::Engine;
use victris_movegpu::Arms;

const NAMES: [&str; 3] = ["gun", "push", "frost"];
/// the classes a place is in, by weapon: how good the best shot or push is there, else how far apart
const GUN: [f32; 6] = [0.05, 0.1, 0.25, 0.5, 0.8, 1.01];
const PUSH: [f32; 7] = [0.5, 1.5, 3.0, 5.0, 8.0, 12.0, 20.1];
const FAR: [i32; 6] = [2, 4, 6, 8, 12, 99];
const CLASSES: usize = 24;
/// what the other may do: step or not, and by how long its dash still takes (ready, 1 to 3 ticks, 4 to 6, 7 to 9, 10 and more: it
/// has just dashed)
const MAY: usize = 10;
fn may_class(step: bool, dash: i32) -> usize {
    step as usize + 2 * match dash { 0 => 0, 1..=3 => 1, 4..=6 => 2, 7..=9 => 3, _ => 4 }
}

/// what the solver says a frost adds
const ADDS: [f32; 5] = [1.5, 4.0, 7.0, 10.0, 999.0];

fn far(d: i32) -> usize {
    FAR.iter().position(|x| d <= *x).unwrap()
}

/// (`aim` the gun's best aim, `push` the hp the best push brings by habit)
fn class(k: usize, aim: f32, push: f32, d: i32) -> usize {
    match k {
        0 if aim > 0.0 => GUN.iter().position(|x| aim < *x).unwrap(),
        0 => 6 + far(d),
        1 if push > 0.05 => PUSH.iter().position(|x| push < *x).unwrap(),
        1 => 7 + far(d),
        // (frost: 7 tiles, a circle of 1, 6 ticks later)
        _ => far(d) + if aim > 0.0 { 0 } else { 6 },
    }
}

#[derive(Clone, Copy, Default)]
struct Cell {
    ticks: f64,
    ready: f64,
    used: f64,
    hp: f64,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let word = |n: &str| args.iter().position(|a| a == n).map(|i| args[i + 1].clone());
    let (them, whole, elsewhere) = (word("--them").unwrap_or("songbird".into()), args.iter().any(|a| a == "--all"), args.iter().any(|a| a == "--waiting"));
    let e = Engine::shipped(&args[0]);
    let m = MoveMap::new(&e, |_| true);
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[1]).unwrap()).unwrap();
    let (n, w) = (m.tiles.len(), m.n_waits());
    let aims: Vec<f32> = std::fs::read(&args[2]).unwrap().chunks_exact(2).map(|x| u16::from_le_bytes([x[0], x[1]]) as f32 / 65535.0).collect();
    let facts = victris_engine::movemap::facts::Facts::of(&e);
    let open = *m.tiles.iter().find(|t| (0..GOS).all(|g| m.may(**t, 0, g).is_some())).unwrap();
    let can: Vec<usize> = (0..w).map(|x| m.may(open, x, 1).is_some() as usize + 2 * m.may(open, x, 9).is_some() as usize).collect();
    let may: Vec<usize> = (0..w).map(|x| may_class(can[x] & 1 != 0, m.waits[x].dash)).collect();
    println!("waits (step, dash, held; class): {:?}", (0..w).map(|x| (m.waits[x].step, m.waits[x].dash, m.waits[x].held, may[x])).collect::<Vec<_>>());
    let kinds = weapons(&e);
    let rep = RawTurn::IDLE.with_burst(kinds[1] as u8);
    // the odds of the one who is pushed: [ours push: NAME moves, theirs push: the others move]
    let odds: [Odds; 2] = [&args[3], &args[4]].map(|f| {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(f).unwrap()).unwrap();
        let weights: Vec<f32> = serde_json::from_value(v["weights"]["weapons, now"].clone()).unwrap();
        let mut s = e.new_match(0);
        s.tick = 100;
        s.pads.iter_mut().for_each(|p| (p.available, p.respawn_tick) = (false, 500));
        Odds::new(facts, &e, &s, 0, &weights)
    });
    // what a push brings from a tile beside the other, if both are there when it goes off
    let free = Wait { step: 0, dash: 0, held: 0 };
    let mut beside: HashMap<(u16, u16), f32> = HashMap::new();
    for a in &m.tiles {
        for t in m.tiles.iter().filter(|t| chebyshev(m.tile(*a), m.tile(**t)) == 1) {
            let mut s = position(&e, [m.tile(*a), m.tile(*t)], [free; 2]);
            let before = s.fighters[1].hp;
            e.step(&mut s, &[rep, RawTurn::IDLE]);
            beside.insert((*a, *t), (before - s.fighters[1].hp) as f32);
        }
    }
    println!("{}: beside each other in {} places; the push brings 5 hp in {}, with the wall in {}", args[0], beside.len(), beside.values().filter(|x| **x == 5.0).count(), beside.values().filter(|x| **x > 5.0).count());
    // the hp the best push brings by the other's habit, whatever move we make with it: by our tile, the other's, and what it may do
    let best_push: Vec<Vec<f32>> = (0..2).map(|side| {
        let hands = std::thread::available_parallelism().map_or(4, |x| x.get()).min(6);
        let rows: Vec<Vec<(usize, Vec<f32>)>> = std::thread::scope(|sc| {
            let hs: Vec<_> = (0..hands).map(|h| {
                let (m, odds, beside, can) = (&m, &odds, &beside, &can);
                sc.spawn(move || (0..n).filter(|i| i % hands == h).map(|i| {
                    let a = m.tiles[i];
                    let mut row = vec![0f32; n * 4];
                    for (j, t) in m.tiles.iter().enumerate().filter(|(j, t)| *j != i && chebyshev(m.tile(a), m.tile(**t)) <= 8) {
                        for c in 0..4 {
                            let Some(x) = can.iter().position(|y| *y == c) else { continue };
                            let q: Vec<(usize, f32)> = (0..GOS).filter(|y| m.may(*t, x, *y).is_some()).map(|y| (y, if c == 0 { 1.0 } else { odds[side].of(m.place(a), c, y)[m.place(*t)] })).collect();
                            let all: f32 = q.iter().map(|y| y.1).sum();
                            row[j * 4 + c] = (0..GOS).filter(|go| m.may(a, 0, *go).is_some()).map(|go| {
                                q.iter().map(|(y, p)| p * beside.get(&m.after(a, *t, go, *y)).copied().unwrap_or(0.0)).sum::<f32>() / all
                            }).fold(0.0, f32::max);
                        }
                    }
                    (i, row)
                }).collect())
            }).collect();
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let mut v = vec![0f32; n * n * 4];
        rows.into_iter().flatten().for_each(|(i, r)| v[i * n * 4..(i + 1) * n * 4].copy_from_slice(&r));
        v
    }).collect();

    // the frost setups: by both places, whether the other just dashed (else 7 ticks and more), whether it can step: what a frost adds
    let mut kinds_of: HashMap<(usize, usize, bool, bool), [f32; 2]> = HashMap::new();
    if let Some(f) = word("--frost") {
        for x in std::fs::read_to_string(f).unwrap().lines().filter(|x| !x.trim().is_empty()) {
            let x: serde_json::Value = serde_json::from_str(x).unwrap();
            let just = match x["their_dash"].as_str().unwrap() { "just used" => true, "7 or more" => false, _ => continue };
            let tile = |k: &str| m.tile_at([0, 1].map(|z| x[k][z].as_i64().unwrap() as i32));
            let (a, t, adds, times) = (tile("me"), tile("them"), x["adds"].as_f64().unwrap() as f32, x["real_turns"].as_f64().unwrap() as f32);
            for by in [(false, false), (true, false), (false, true), (true, true)].map(|(x, y)| victris_engine::movemap::Mirror { x, y }) {
                let c = kinds_of.entry((m.place(m.image(a, by)), m.place(m.image(t, by)), just, x["them_step"].as_i64().unwrap() == 0 && !just)).or_default();
                *c = [c[0] + adds * times, c[1] + times];
            }
        }
        println!("{} places with a frost setup", kinds_of.len());
    }
    let follow = args.iter().any(|a| a == "--follow");
    // the class a place is in for a weapon
    let class_at = |q: usize, k: usize, a: usize, t: usize, x: usize, d: i32| {
        if k == 2 && m.waits[x].dash >= 7 {
            let just = m.waits[x].held > 0;
            if let Some(c) = kinds_of.get(&(a, t, just, can[x] & 1 != 0 && !just)) {
                return 12 + ADDS.iter().position(|y| c[0] / c[1] < *y).unwrap();
            }
        }
        class(k, aims[(a * n + t) * w + x], best_push[q][(a * n + t) * 4 + can[x]], d)
    };

    let mut files: Vec<_> = std::fs::read_dir(&args[5]).unwrap().map(|f| f.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect();
    files.sort();
    // [half][who: 0 ours, 1 theirs][weapon][what the other may do][class]
    let mut all = vec![[[[[Cell::default(); CLASSES]; MAY]; 3]; 2]; 2];
    // the same by who has a power-up [nobody, the shooter, the other, both], both halves
    let mut by_power = vec![[[[[Cell::default(); CLASSES]; MAY]; 3]; 2]; 4];
    // (the other stunned) [who][weapon][how far]
    let mut stunned = [[[Cell::default(); 6]; 3]; 2];
    let (mut inside, mut outside) = ([[0f64; 3]; 2], [[0f64; 3]; 2]);
    let mut started: Vec<Start> = Vec::new();
    // where a setup would be on with every weapon ready: how often one is, by [who][its net][was one so the tick before]
    let mut there = [[[[0f64; 7]; 2]; 6]; 2];
    // where none would be: how often one is all the same, as a weapon of the other's waits: by [who][how far][what the other may do]
    // ticks, starts, their net
    let mut else_on = [[[[0f64; 3]; MAY]; 6]; 2];
    let mut by_place = [[[[0f64; 7]; MAY]; 6]; 2];
    let mut usual: HashMap<(usize, usize, bool, bool), [f64; 3]> = HashMap::new();
    let (mut games, mut events, mut wrong) = (0usize, Vec::new(), 0);
    for f in files {
        let Ok(r) = parse_replay(&std::fs::read_to_string(&f).unwrap()) else { continue };
        if r.engine.map.name != e.map.name || r.ticks.len() < 20 {
            continue;
        }
        let who = [0, 1].map(|i| r.bots[i].starts_with(&them) as usize);
        if who[0] == who[1] {
            continue;
        }
        let half = if whole { 0 } else { games % 2 };
        games += 1;
        let mut s = r.engine.new_match(r.seed);
        // until which tick each is in a setup of its own; the shots under way: whose, which weapon, the class it was fired in
        let mut until = [-1i32; 2];
        let mut was = [false; 2];
        let mut shots: HashMap<u32, Option<Where>> = HashMap::new();
        let mut thrown: [Option<Option<Where>>; 2] = [None; 2];
        let mut line: Vec<([f64; 2], Option<Vec<Start>>, Option<(usize, usize, bool, bool)>)> = Vec::new();
        for turn in &r.ticks {
            let feet = [0, 1].map(|i| { let w = wait_of(&s, i); m.waits.iter().position(|x| *x == w) });
            let at = [0, 1].map(|i| m.tile_at(s.fighters[i].pos));
            let d = chebyshev(s.fighters[0].pos, s.fighters[1].pos);
            let arms = [0, 1].map(|i| waits(&s, i, &kinds));
            let mut starts = Vec::new();
            if let ([Some(x), Some(y)], true) = (feet, (0..2).all(|i| s.tick > until[i]) && at[0] != at[1]) {
                for i in 0..2 {
                    let lit = [0, 1].map(|j| Arms { waits: [0; 3], power: if arms[j].1 > 0 { 15 } else { 0 } });
                    let (a, b, wa, wb) = if i == 0 { (at[0], at[1], x, y) } else { (at[1], at[0], y, x) };
                    let ask = victris_movegpu::asks(&m, if i == 0 { lit } else { [lit[1], lit[0]] }, wa, wb);
                    let said = pack.best(a as usize, b as usize, ask[0]).map_or(0.0, |on| pack.win(on).net as f64);
                    let is = pack.on(&s, i).map_or(0.0, |on| pack.win(on).net as f64);
                    let z = if said <= 0.0 { 0 } else { 1 + [6.0, 9.0, 13.0, 18.0, 999.0].iter().position(|t| said < *t).unwrap() };
                    let c = &mut there[who[i]][z][was[i] as usize];
                    *c = [c[0] + 1.0, c[1] + said, c[2] + (is > 0.0) as u8 as f64, c[3] + is.max(0.0), c[4] + (arms[i].0[3] == 0) as u8 as f64, c[5] + (arms[i].0[4] == 0) as u8 as f64, c[6] + (arms[i].0[5] == 0) as u8 as f64];
                    let c = &mut by_place[who[i]][far(d)][may[wb]];
                    *c = [c[0] + 1.0, c[1] + (z > 0) as u8 as f64, c[2] + (z > 0 && is > 0.0) as u8 as f64, c[3] + if z > 0 { said } else { 0.0 }, c[4] + if z > 0 { is.max(0.0) } else { 0.0 }, c[5] + (z == 0 && is > 0.0) as u8 as f64, c[6] + if z == 0 { is.max(0.0) } else { 0.0 }];
                    if z == 0 {
                        let c = &mut else_on[who[i]][far(d)][may[wb]];
                        *c = [c[0] + 1.0, c[1] + (is > 0.0) as u8 as f64, c[2] + is.max(0.0)];
                    }
                    was[i] = said > 0.0;
                }
            } else {
                was = [false; 2];
            }
            for i in 0..2 {
                // (one that costs as much as it brings counts for nothing in the table)
                if let Some(on) = pack.on(&s, i).filter(|on| feet[i].is_some() && pack.win(*on).net > 0.0) {
                    let win = *pack.win(on);
                    if s.tick > until[i] {
                        let did = |t: &RawTurn| (go_of(t), if let AttackIn::Named { attack, .. } = t.attack { attack as usize + 1 } else { 0 });
                        let made = pack.turns(on).iter().any(|(_, t)| did(t) == did(&turn.turns[i]));
                        starts.push(Start { place: (far(d), may[feet[1 - i].unwrap_or(0)]), who: who[i], half: (games - 1) % 2, net: win.net as f64, gain: win.gain as f64, ticks: win.ticks, made, took: [0.0; 2], early: [0.0; 2], usual: [0.0; 2], cell: (0, 0, false, false) });
                    }
                    until[i] = until[i].max(s.tick + win.ticks as i32);
                }
            }
            let places: [[Option<Where>; 3]; 2] = [0, 1].map(|i| [0, 1, 2].map(|k| {
                if feet[i].is_none() || s.tick <= until[i] || at[0] == at[1] {
                    return None;
                }
                let Some(x) = feet[1 - i] else { return Some(Where::Stunned(who[i], k, far(d))) };
                let (a, t) = (m.place(at[i]), m.place(at[1 - i]));
                Some(Where::At(who[i], k, may[x], class_at(who[i], k, a, t, x, d), (arms[i].1 > 0) as usize + 2 * (arms[1 - i].1 > 0) as usize))
            }));
            // (one slowed by a frost, its feet as the map has no wait for: what gun and push take goes to that frost)
            let goes = [0, 1].map(|i| [0, 1].map(|k| {
                let o = &s.fighters[1 - i];
                let slowed = follow && feet[i].is_some() && feet[1 - i].is_none() && o.state == victris_engine::state::FState::Idle && s.tick > until[i];
                if slowed { thrown[i].flatten() } else { places[i][k] }
            }));
            let mut on = |x: Option<Where>, f: &dyn Fn(&mut Cell)| match x {
                Some(Where::At(q, k, c, z, lit)) => {
                    f(&mut all[half][q][k][c][z]);
                    f(&mut by_power[lit][q][k][c][z]);
                }
                Some(Where::Stunned(q, k, z)) => f(&mut stunned[q][k][z]),
                None => {}
            };
            for i in 0..2 {
                for k in 0..3 {
                    on(places[i][k], &|c| { c.ticks += 1.0; c.ready += (arms[i].0[3 + k] == 0) as u8 as f64; });
                }
            }
            let before = [0, 1].map(|i| s.fighters[i].hp as f64);
            r.engine.step_events(&mut s, &turn.turns, &mut events);
            for x in &events {
                match x {
                    Event::ProjectileSpawn { owner, projectile, .. } => {
                        let i = *owner as usize - 1;
                        on(places[i][0], &|c| c.used += 1.0);
                        shots.insert(*projectile, goes[i][0]);
                    }
                    Event::ProjectileEnd { projectile, reason: "hit", .. } => {
                        if let Some(x) = shots.remove(projectile) {
                            on(x, &|c| c.hp += 12.0);
                        }
                    }
                    Event::Repulse { owner, .. } => on(places[*owner as usize - 1][1], &|c| c.used += 1.0),
                    Event::AreaSpawn { owner, .. } => {
                        let i = *owner as usize - 1;
                        on(places[i][2], &|c| c.used += 1.0);
                        thrown[i] = Some(places[i][2]);
                    }
                    Event::Hit { attacker, attack, .. } if *attack as usize == kinds[2] => if let Some(x) = thrown[*attacker as usize - 1] { on(x, &|c| c.hp += 14.0) },
                    Event::Hit { attacker, attack, .. } if *attack as usize == kinds[1] => on(goes[*attacker as usize - 1][1], &|c| c.hp += 5.0),
                    Event::WallSlam { attacker, .. } => on(goes[*attacker as usize - 1][1], &|c| c.hp += 15.0),
                    _ => {}
                }
                if let Event::Hit { attacker, attack, damage, .. } = x {
                    let (i, k) = (*attacker as usize - 1, kinds.iter().position(|k| *k == *attack as usize).unwrap());
                    let from = match k { 0 => &places[i][0], 1 => &places[i][1], _ => &thrown[i].unwrap_or(None) };
                    (if from.is_some() { &mut outside } else { &mut inside })[who[i]][k] += *damage as f64;
                }
                if let Event::WallSlam { attacker, damage, .. } = x {
                    let i = *attacker as usize - 1;
                    (if places[i][1].is_some() { &mut outside } else { &mut inside })[who[i]][1] += *damage as f64;
                    wrong += (places[i][1].is_none() && s.tick - 1 > until[i] && feet[i].is_some()) as usize;
                }
            }
            // (by who took it: ours, theirs)
            let mut took = [0.0; 2];
            (0..2).for_each(|i| took[who[i]] = (before[1 - i] - s.fighters[1 - i].hp as f64).max(0.0));
            let hp = |q: usize| { let i = who.iter().position(|x| *x == q).unwrap(); ((before[i] / 20.0) as usize).min(6) };
            let lit = |q: usize| arms[who.iter().position(|x| *x == q).unwrap()].1 > 0;
            let cell = (hp(0), hp(1), lit(0), lit(1));
            line.push((took, (!starts.is_empty()).then_some(starts), (feet[0].is_some() && feet[1].is_some()).then_some(cell)));
        }
        let mut sum = [0f64; 2];
        let hits: Vec<[f64; 2]> = line.iter().map(|x| x.0).collect();
        for (i, (took, starts, cell)) in line.into_iter().enumerate().rev() {
            sum = [0, 1].map(|q| took[q] + 0.98 * sum[q]);
            if let Some(c) = cell {
                let u = usual.entry(c).or_default();
                *u = [u[0] + 1.0, u[1] + sum[0], u[2] + sum[1]];
                for mut x in starts.into_iter().flatten() {
                    (x.took, x.cell) = (sum, c);
                    x.early = hits[i..hits.len().min(i + x.ticks as usize + 1)].iter().rev().fold([0.0; 2], |s, h| [0, 1].map(|q| h[q] + 0.98 * s[q]));
                    started.push(x);
                }
            }
        }
    }
    println!("{games} games; hp outside setups (inside or while in one): ours {:.1?} ({:.1?}), theirs {:.1?} ({:.1?}) a game, by gun, push with wall, frost; {wrong} wall hits not placed",
        outside[0].map(|x| x / games as f64), inside[0].map(|x| x / games as f64), outside[1].map(|x| x / games as f64), inside[1].map(|x| x / games as f64));

    for q in 0..2 {
        for (z, name) in ["none", "under 6", "under 9", "under 13", "under 18", "18 and more"].iter().enumerate() {
            let line: Vec<String> = [0, 1].iter().map(|k| { let c = there[q][z][*k]; let n = c[0].max(1.0); format!("{:.0} ticks, {:.1} net, really on {:.3}, {:.2} net; gun, push, frost ready {:.2} {:.2} {:.2}", c[0], c[1] / n, c[2] / n, c[3] / n, c[4] / n, c[5] / n, c[6] / n) }).collect();
            println!("  {} setup with every weapon ready, {name}: new {} | since a tick {}", ["our", "their"][q], line[0], line[1]);
        }
    }

    // the rates, each drawn to the one for whatever the other may do by as much as 20 ready ticks
    const HOLD: f64 = 20.0;
    let mut rates = vec![[[[[0f64; 3]; CLASSES]; MAY]; 3]; 2];
    let mut said = Vec::new();
    for q in 0..2 {
        for k in 0..3 {
            for z in 0..CLASSES {
                let sum = |half: usize, c: std::ops::Range<usize>| c.fold(Cell::default(), |s, c| { let x = all[half][q][k][c][z]; Cell { ticks: s.ticks + x.ticks, ready: s.ready + x.ready, used: s.used + x.used, hp: s.hp + x.hp } });
                let x = sum(0, 0..MAY);
                let pool = x.hp / x.ready.max(1.0);
                for c in 0..MAY {
                    let y = all[0][q][k][c][z];
                    let ready = (y.hp + HOLD * pool) / (y.ready + HOLD);
                    let share = (y.ready + HOLD * x.ready / x.ticks.max(1.0)) / (y.ticks + HOLD);
                    rates[q][k][c][z] = [ready, ready * share, (y.used + HOLD * x.used / x.ready.max(1.0)) / (y.ready + HOLD)];
                }
                if x.ticks > 0.0 {
                    let o = sum(1, 0..MAY);
                    let by: Vec<String> = (0..MAY).map(|c| { let (y, v) = (all[0][q][k][c][z], all[1][q][k][c][z]); format!("{:.2}/{:.2} ({:.0})", y.hp / y.ready.max(1.0), v.hp / v.ready.max(1.0), y.ready + v.ready) }).collect();
                    println!("  {} {:<5} {:<22} {:>7.0} ready ticks of {:>7.0}, used in {:.2}; {:.3} hp a ready tick (the other half {:.3}); by what the other may do (nothing, step with the dash ready, back in 1 to 3, in 4 to 6, 7 to 9, just dashed): {}", ["ours  ", "theirs"][q], NAMES[k], name(k, z), x.ready + o.ready, x.ticks + o.ticks, (x.used + o.used) / (x.ready + o.ready).max(1.0), pool, o.hp / o.ready.max(1.0), by.join("  "));
                    said.push(json!({"who": q, "weapon": NAMES[k], "class": name(k, z), "ready": x.ready + o.ready, "ticks": x.ticks + o.ticks, "used": x.used + o.used, "hp": x.hp + o.hp}));
                }
            }
            // the other half
            let (mut was, mut by, mut flat) = ([0f64; MAY], [0f64; MAY], [0f64; MAY]);
            for c in 0..MAY {
                for z in 0..CLASSES {
                    let y = all[1][q][k][c][z];
                    let x = (0..MAY).fold([0.0; 2], |s, c| [s[0] + all[0][q][k][c][z].hp, s[1] + all[0][q][k][c][z].ready]);
                    (was[c], by[c], flat[c]) = (was[c] + y.hp, by[c] + y.ready * rates[q][k][c][z][0], flat[c] + y.ready * x[0] / x[1].max(1.0));
                }
            }
            println!("  {} {}: the other half really {:.0?} hp by what the other may do, by these rates {:.0?} (by place alone {:.0?})", ["ours", "theirs"][q], NAMES[k], was, by, flat);
        }
        for k in 0..3 {
            println!("  {} {} with the other stunned, by how far: {}", ["ours", "theirs"][q], NAMES[k], (0..4).map(|z| { let x = stunned[q][k][z]; format!("{} or less {:.2} hp a ready tick ({:.0})", FAR[z], x.hp / x.ready.max(1.0), x.ready) }).collect::<Vec<_>>().join(", "));
        }
    }

    // what comes of a setup that is started
    let of = |x: &Start| { let u = usual[&x.cell]; [u[1] / u[0], u[2] / u[0]] };
    started.iter_mut().for_each(|x| x.usual = of(x));
    for q in 0..2 {
        for made in [true, false] {
            for (from, to) in [(0.0, 99.0), (0.0, 8.0), (8.0, 12.0), (12.0, 18.0), (18.0, 99.0)] {
                for half in 0..2 {
                    let v: Vec<&Start> = started.iter().filter(|x| x.who == q && x.made == made && x.half == half && (from..to).contains(&x.net)).collect();
                    let mean = |f: &dyn Fn(&Start) -> f64| v.iter().map(|x| f(x)).sum::<f64>() / v.len().max(1) as f64;
                    println!("  {} setup on{}, net {from} to {to}, half {half}: {} times; net {:.1}, gain {:.1} in {:.1} ticks; within them really ours {:.1}, theirs {:.1}; to come in all ours {:.1}, theirs {:.1}; usual with that hp {:.1} and {:.1}",
                        ["our", "their"][q], if made { " and started" } else { ", not started" }, v.len(), mean(&|x| x.net), mean(&|x| x.gain), mean(&|x| x.ticks as f64), mean(&|x| x.early[0]), mean(&|x| x.early[1]), mean(&|x| x.took[0]), mean(&|x| x.took[1]), mean(&|x| x.usual[0]), mean(&|x| x.usual[1]));
                }
            }
        }
    }

    // what comes after one, by where it starts
    for q in 0..2 {
        for z in 0..3 {
            for (from, to) in [(0, 1), (2, 5), (6, 9)] {
                for dying in [false, true] {
                    let v: Vec<&Start> = started.iter().filter(|x| x.who == q && (q == 1 || x.made) && x.place.0 == z && (from..=to).contains(&x.place.1) && !(x.cell.2 || x.cell.3) && (x.cell.0.min(x.cell.1) < 4) == dying).collect();
                    let mean = |f: &dyn Fn(&Start) -> f64| v.iter().map(|x| f(x)).sum::<f64>() / v.len().max(1) as f64;
                    println!("  after {} setup from {} or less, the other may {from} to {to}, {}: {} times; ours {:.1}, theirs {:.1}; usual with that hp {:.1} and {:.1}", ["our", "their"][q], FAR[z], if dying { "one under 80 hp" } else { "both 80 hp and more" }, v.len(),
                        mean(&|x| x.took[0] - x.early[0]), mean(&|x| x.took[1] - x.early[1]), mean(&|x| x.usual[0]), mean(&|x| x.usual[1]));
                }
            }
        }
    }

    // the same by who has a power-up (theirs: started or not)
    for q in 0..2 {
        for (lit, name) in [((false, false), "nobody"), ((true, false), "ours"), ((false, true), "theirs"), ((true, true), "both")] {
            let v: Vec<&Start> = started.iter().filter(|x| x.who == q && (q == 1 || x.made) && (x.cell.2, x.cell.3) == lit).collect();
            let mean = |f: &dyn Fn(&Start) -> f64| v.iter().map(|x| f(x)).sum::<f64>() / v.len().max(1) as f64;
            println!("  {} setup on, power-up {name}: {} times; net {:.1}; within its ticks ours {:.1}, theirs {:.1}; after them ours {:.2} and theirs {:.2} of the usual", ["our", "their"][q], v.len(), mean(&|x| x.net), mean(&|x| x.early[0]), mean(&|x| x.early[1]),
                mean(&|x| x.took[0] - x.early[0]) / mean(&|x| x.usual[0]), mean(&|x| x.took[1] - x.early[1]) / mean(&|x| x.usual[1]));
        }
    }

    // what comes of a setup by its net, for `Paid`: a line through what it brought, the rest on average
    let line = |q: usize| {
        let v: Vec<&Start> = started.iter().filter(|x| x.who == q && (q == 1 || x.made) && x.net < 18.0).collect();
        let k = v.len() as f64;
        let [x, y] = [v.iter().map(|x| x.net).sum::<f64>() / k, v.iter().map(|x| x.early[q]).sum::<f64>() / k];
        let slope = v.iter().map(|z| (z.net - x) * (z.early[q] - y)).sum::<f64>() / v.iter().map(|z| (z.net - x).powi(2)).sum::<f64>();
        let after = [0, 1].map(|i| v.iter().map(|z| z.took[i] - z.early[i]).sum::<f64>() / v.iter().map(|z| z.usual[i]).sum::<f64>());
        ([y - slope * x, slope], v.iter().map(|z| z.early[1 - q]).sum::<f64>() / k, after)
    };
    let (ours, theirs) = (line(0), line(1));
    let paid = json!({"ready": if elsewhere { ready_of(&there) } else { [1.0; 2] }, "ours": [ours.0[0], ours.0[1], 11.3, 0.6], "theirs": theirs.0, "cost": [ours.1, theirs.1], "after": [ours.2, theirs.2]});
    // how often a setup that is there with every weapon ready really is, and what those bring in a tick that are on elsewhere
    let ready = ready_of(&there);
    let extra: Vec<Vec<Vec<f64>>> = (0..2).map(|q| {
        let all = else_on[q].iter().flatten().fold([0.0; 3], |s, c| [0, 1, 2].map(|k| s[k] + c[k]));
        let net = all[2] / all[1];
        println!("  {} setups on where none would be with every weapon ready: {:.0} in {:.0} ticks, net {net:.1}; how often in a tick, by how far and what the other may do:", ["our", "their"][q], all[1], all[0]);
        (0..6).map(|z| {
            let row = else_on[q][z].iter().fold([0.0; 2], |s, c| [s[0] + c[0], s[1] + c[1]]);
            let v: Vec<f64> = (0..MAY).map(|c| { let x = else_on[q][z][c]; (x[1] + HOLD * row[1] / row[0].max(1.0)) / (x[0] + HOLD) }).collect();
            println!("    {} or less: {:.3?}", FAR[z], v);
            v
        }).collect()
    }).collect();
    println!("  a setup there is really on in {ready:.3?}");
    let nets = [0, 1].map(|q| { let all = else_on[q].iter().flatten().fold([0.0; 3], |s, c| [0, 1, 2].map(|k| s[k] + c[k])); all[2] / all[1] });
    // what such a setup brings more or less there than the mean one (`other`) the table is told of: goes to the hp a tick of that place
    let bring = |q: usize, net: f64| if q == 0 { (ours.0[0] + ours.0[1] * net).min(11.3 + 0.6 * net) } else { theirs.0[0] + theirs.0[1] * net };
    let more: Vec<Vec<Vec<f64>>> = (0..2).map(|q| (0..6).map(|z| (0..MAY).map(|c| {
        let x = else_on[q][z][c];
        let p = extra[q][z][c];
        if elsewhere && args.iter().any(|a| a == "--nets") { p * (bring(q, (x[2] + HOLD * nets[q]) / (x[1] + HOLD)) - bring(q, nets[q])) / (1.0 - p) } else { 0.0 }
    }).collect()).collect()).collect();
    let mut paid = paid;
    paid["other"] = json!(if elsewhere { nets } else { [0.0; 2] });
    for q in 0..2 {
        for z in 0..3 {
            for (c, x) in by_place[q][z].iter().enumerate() {
                println!("  {} {} or less, other may {c}: {:.0} ticks; one with every weapon ready in {:.3}, of these really on {:.2}, net {:.1}, really {:.1}; else on in {:.3}, net {:.1}", ["our", "their"][q], FAR[z], x[0], x[1] / x[0], x[2] / x[1], x[3] / x[1], x[4] / x[2], x[5] / (x[0] - x[1]), x[6] / x[5]);
            }
        }
    }
    println!("  paid: {paid}");

    // and gun, push and frost by who has one, the rates held against it
    for q in 0..2 {
        for k in 0..3 {
            let said: Vec<String> = ["nobody", "the shooter", "the other", "both"].iter().enumerate().map(|(lit, name)| {
                let mut s = [0f64; 5];
                for c in 0..MAY {
                    for z in 0..CLASSES {
                        let x = by_power[lit][q][k][c][z];
                        s = [s[0] + x.ticks, s[1] + x.ready, s[2] + x.used, s[3] + x.hp, s[4] + x.ticks * rates[q][k][c][z][1]];
                    }
                }
                format!("{name} {:.0} ticks, ready {:.2}, used in {:.2} of these, {:.0} hp, by the table {:.0}", s[0], s[1] / s[0], s[2] / s[1], s[3], s[4])
            }).collect();
            println!("  {} {} with a power-up on: {}", ["our", "their"][q], NAMES[k], said.join("; "));
        }
    }

    // the tables
    let fill = |q: usize, k: usize, z: usize| -> Vec<f32> {
        let mut v = Vec::with_capacity(n * n * w);
        for a in 0..n {
            for t in 0..n {
                let d = chebyshev(m.tile(m.tiles[a]), m.tile(m.tiles[t]));
                for x in 0..w {
                    v.push(if a == t { 0.0 } else { rates[q][k][may[x]][class_at(q, k, a, t, x, d)][z] as f32 });
                }
            }
        }
        v
    };
    let bytes = |v: &[f32]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
    let (mut one, mut mean, mut used, mut chance) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for q in 0..2 {
        (0..3).for_each(|k| one.extend(bytes(&fill(q, k, 0))));
        (0..3).for_each(|k| used.extend(bytes(&fill(q, k, 2))));
        let three = [0, 1, 2].map(|k| fill(q, k, 1));
        let extra = |i: usize| if i / w / n == i / w % n { 0.0 } else { extra[q][far(chebyshev(m.tile(m.tiles[i / w / n]), m.tile(m.tiles[i / w % n])))][may[i % w]] as f32 };
        let more = |i: usize| if i / w / n == i / w % n { 0.0 } else { more[q][far(chebyshev(m.tile(m.tiles[i / w / n]), m.tile(m.tiles[i / w % n])))][may[i % w]] as f32 };
        mean.extend(bytes(&(0..n * n * w).map(|i| (three[0][i] + three[1][i] + three[2][i] + more(i)).max(0.0)).collect::<Vec<f32>>()));
        chance.extend(bytes(&(0..n * n * w).map(extra).collect::<Vec<f32>>()));
    }
    std::fs::write(format!("{}.f32", args[6]), one).unwrap();
    std::fs::write(format!("{}-mean.f32", args[6]), mean).unwrap();
    std::fs::write(format!("{}-used.f32", args[6]), used).unwrap();
    if elsewhere {
        std::fs::write(format!("{}-waiting.f32", args[6]), chance).unwrap();
    }
    std::fs::write(format!("{}.json", args[6]), serde_json::to_string_pretty(&json!({"map": args[0], "games": games, "them": them, "paid": paid, "counts": said})).unwrap()).unwrap();
}

fn ready_of(there: &[[[[f64; 7]; 2]; 6]; 2]) -> [f64; 2] {
    [0, 1].map(|q| { let c = (1..6).flat_map(|z| there[q][z]).fold([0.0; 2], |s, c| [s[0] + c[0], s[1] + c[2]]); c[1] / c[0] })
}

#[derive(Clone, Copy)]
enum Where {
    /// who, weapon, what the other may do, class; the shooter with a power-up, the other with one
    At(usize, usize, usize, usize, usize),
    Stunned(usize, usize, usize),
}

struct Start {
    /// how far apart, and what the other may do
    place: (usize, usize),
    who: usize,
    half: usize,
    net: f64,
    gain: f64,
    ticks: u32,
    made: bool,
    took: [f64; 2],
    early: [f64; 2],
    usual: [f64; 2],
    cell: (usize, usize, bool, bool),
}

fn name(k: usize, z: usize) -> String {
    let far = |z: usize| FAR.get(z).map_or("?".into(), |d| format!("{d} or less away"));
    match k {
        0 if z < 6 => format!("best aim under {}", GUN[z]),
        0 => format!("no aim, {}", far(z - 6)),
        1 if z < 7 => format!("best push under {}", PUSH[z]),
        1 => format!("no push, {}", far(z - 7)),
        _ if z < 6 => format!("aim, {}", far(z)),
        _ if z < 12 => format!("no aim, {}", far(z - 6)),
        _ => format!("adds under {}", ADDS.get(z - 12).unwrap_or(&0.0)),
    }
}
