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
//! With --self what one hits while it is itself slowed or stunned, no setup under way, goes to where it last stood free.
//! With --once (and --chains) every hp of the games counts in one place only (`once`): OUT-mean and `paid` are from that count, and
//! what setups bring is by the kind of place (`classes` in OUT.json; OUT-waiting.f32 says which kind each place is).
//! With --from TICK only from then on: at first every weapon is ready, and more is hit from any place.
//! With --nets what such a setup brings there more or less than on average is part of OUT-mean.f32.
//! With --waiting OUT-waiting.f32, in the same order: how often in a tick a setup is on that would not be with every weapon ready.
//! OUT-used.f32: the same, the share of these ready ticks in which it was used.
//! OUT-weapons.f32: ours then theirs, of each gun, push, frost: hp a tick as it is ready on average (OUT-mean.f32 is their sum).
//! With --once OUT-fit.f32: ours then theirs, of each how often gun, push, frost is ready there, then how often each is used when ready;
//! `paid.hot` in OUT.json: how often a setup begins while one weapon waits, and how often each waits how long (`hot`).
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

/// how far for the setups: beside each other they bring more than two tiles apart
const BANDS: [i32; 7] = [1, 2, 4, 6, 8, 12, 99];
fn band(d: i32) -> usize {
    BANDS.iter().position(|x| d <= *x).unwrap()
}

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
        let mut weights: Vec<f32> = serde_json::from_value(v["weights"]["weapons, now"].clone()).unwrap();
    weights.resize(victris_engine::habits::WEIGHTS, 0.0);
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
    let chains = args.iter().any(|a| a == "--chains");
    let itself = args.iter().any(|a| a == "--self");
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
    let ways = args.iter().any(|a| a == "--ways");
    let once_only = args.iter().any(|a| a == "--once");
    let mut every_way: Vec<Vec<Step>> = Vec::new();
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
        // (where each last stood free of everything, and when)
        let mut stood: [([Option<Where>; 3], i32); 2] = [([None; 3], -99); 2];
        // (--ways: tick by tick; the tick a shot was fired in, and the frost of each)
        let mut way: Vec<Step> = Vec::new();
        let (mut fired, mut cast): (HashMap<u32, (usize, usize)>, [usize; 2]) = (HashMap::new(), [0; 2]);
        let mut raw_fired: HashMap<u32, usize> = HashMap::new();
        let mut cause: [Option<(usize, usize)>; 2] = [None; 2];
        let mut line: Vec<([f64; 2], Option<Vec<Start>>, Option<(usize, usize, bool, bool)>)> = Vec::new();
        for turn in &r.ticks {
            let feet = [0, 1].map(|i| { let w = wait_of(&s, i); m.waits.iter().position(|x| *x == w) });
            let at = [0, 1].map(|i| m.tile_at(s.fighters[i].pos));
            let d = chebyshev(s.fighters[0].pos, s.fighters[1].pos);
            let arms = [0, 1].map(|i| waits(&s, i, &kinds));
            let mut starts = Vec::new();
            let (mut begins, mut nets, mut made_it, mut on_ready) = ([0; 2], [0.0f64; 2], [false; 2], [0.0f64; 2]);
            let mut cold = [[[None; 3]; 2]; 2];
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
                    on_ready[i] = said;
                    // (the same with one weapon of its own, or of the other, waiting as it really does and the rest ready)
                    for (whose, j) in [(0, i), (1, 1 - i)] {
                        for k in (0..3).filter(|k| arms[j].0[3 + k] > 0) {
                            let mut lit = lit;
                            lit[j].waits[k] = arms[j].0[3 + k] as i32;
                            let ask = victris_movegpu::asks(&m, if i == 0 { lit } else { [lit[1], lit[0]] }, wa, wb);
                            cold[i][whose][k] = Some(pack.best(a as usize, b as usize, ask[0]).is_some_and(|on| pack.win(on).net > 0.0));
                        }
                    }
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
                        begins[i] = win.ticks as usize;
                        nets[i] = win.net as f64;
                        let did = |t: &RawTurn| (go_of(t), if let AttackIn::Named { attack, .. } = t.attack { attack as usize + 1 } else { 0 });
                        let made = pack.turns(on).iter().any(|(_, t)| did(t) == did(&turn.turns[i]));
                        made_it[i] = made;
                        starts.push(Start { place: (far(d), may[feet[1 - i].unwrap_or(0)]), who: who[i], half: (games - 1) % 2, net: win.net as f64, gain: win.gain as f64, ticks: win.ticks, made, took: [0.0; 2], early: [0.0; 2], usual: [0.0; 2], cell: (0, 0, false, false) });
                    }
                    // (--chains: one that is on when the last is over begins anew; else the two are one, and only the first counts as paid)
                    if !chains || s.tick > until[i] { until[i] = until[i].max(s.tick + win.ticks as i32) }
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
            let lost = [0, 1].map(|i| itself && feet[i].is_none() && (0..2).all(|z| s.tick > until[z]) && s.tick - stood[i].1 <= 10);
            let goes = [0, 1].map(|i| [0, 1, 2].map(|k| {
                if k == 2 { return if lost[i] { stood[i].0[2] } else { places[i][2] } }
                let o = &s.fighters[1 - i];
                let slowed = follow && feet[i].is_some() && feet[1 - i].is_none() && o.state == victris_engine::state::FState::Idle && s.tick > until[i];
                if slowed { thrown[i].flatten() } else if lost[i] { stood[i].0[k] } else { places[i][k] }
            }));
            for i in 0..2 {
                if matches!(places[i][0], Some(Where::At(..))) { stood[i] = (places[i], s.tick) }
            }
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
            let now = way.len();
            way.push(Step {
                who, both: (0..2).all(|i| places[i][0].is_some_and(|x| matches!(x, Where::At(..)))), far: far(d), lit: arms.iter().any(|x| x.1 > 0), hp: before,
                dash: [0, 1].map(|i| feet[1 - i].map_or(0, |x| may[x] / 2)),
                may: [0, 1].map(|i| feet[1 - i].map_or(0, |x| may[x])),
                at: [0, 1].map(|i| [0, 1, 2].map(|k| match places[i][k] { Some(Where::At(_, _, c, z, _)) => Some((c, z)), _ => None })),
                state: [0, 1].map(|i| if at[0] == at[1] || feet[i].is_none() { 3 } else if s.tick <= until[i] { 1 } else if feet[1 - i].is_none() { 2 } else { 0 }),
                ready: [0, 1].map(|i| [0, 1, 2].map(|k| arms[i].0[3 + k] == 0)), used: [[false; 3]; 2], begins, took: [[[0.0; 3]; 4]; 2], hits: [Vec::new(), Vec::new()],
                able: feet[0].is_some() && feet[1].is_some() && at[0] != at[1], feet: feet.map(|x| x.is_some()), cause, raw: [Vec::new(), Vec::new()], nets, half, d,
                made: made_it, on_ready, cold, wait: [0, 1].map(|i| [0, 1, 2].map(|k| arms[i].0[3 + k] as usize)),
            });
            r.engine.step_events(&mut s, &turn.turns, &mut events);
            for x in &events {
                match x {
                    Event::ProjectileSpawn { owner, projectile, .. } => {
                        let i = *owner as usize - 1;
                        on(places[i][0], &|c| c.used += 1.0);
                        way[now].used[i][0] = true;
                        shots.insert(*projectile, goes[i][0]);
                        raw_fired.insert(*projectile, now);
                        fired.insert(*projectile, (i, if way[now].state[i] == 2 && follow && goes[i][0].is_some() { cast[i] } else { now }));
                    }
                    Event::ProjectileEnd { projectile, reason: "hit", .. } => {
                        if let Some(x) = shots.remove(projectile) {
                            on(x, &|c| c.hp += 12.0);
                            let (i, f) = fired[projectile];
                            way[now].hits[i].push((f, 0, 12.0));
                            way[now].raw[i].push((raw_fired[projectile], 0, 12.0));
                        }
                    }
                    Event::Repulse { owner, .. } => { way[now].used[*owner as usize - 1][1] = true; on(places[*owner as usize - 1][1], &|c| c.used += 1.0) }
                    Event::AreaSpawn { owner, .. } => {
                        let i = *owner as usize - 1;
                        on(places[i][2], &|c| c.used += 1.0);
                        way[now].used[i][2] = true;
                        thrown[i] = Some(goes[i][2]);
                        cast[i] = now;
                    }
                    Event::Hit { attacker, attack, .. } if *attack as usize == kinds[2] => if let Some(x) = thrown[*attacker as usize - 1] { on(x, &|c| c.hp += 14.0) },
                    Event::Hit { attacker, attack, .. } if *attack as usize == kinds[1] => on(goes[*attacker as usize - 1][1], &|c| c.hp += 5.0),
                    Event::WallSlam { attacker, .. } => on(goes[*attacker as usize - 1][1], &|c| c.hp += 15.0),
                    _ => {}
                }
                match x {
                    Event::Hit { attacker, attack, .. } if *attack as usize == kinds[2] => { let i = *attacker as usize - 1; let f = cast[i]; way[now].hits[i].push((f, 2, 14.0)) }
                    Event::Hit { attacker, attack, .. } if *attack as usize == kinds[1] => { let i = *attacker as usize - 1; let f = if way[now].state[i] == 2 && follow && goes[i][1].is_some() { cast[i] } else { now }; way[now].hits[i].push((f, 1, 5.0)) }
                    Event::WallSlam { attacker, .. } => { let i = *attacker as usize - 1; let f = if way[now].state[i] == 2 && follow && goes[i][1].is_some() { cast[i] } else { now }; way[now].hits[i].push((f, 1, 15.0)) }
                    _ => {}
                }
                match x {
                    Event::Hit { attacker, attack, .. } if *attack as usize == kinds[2] => { let i = *attacker as usize - 1; way[now].raw[i].push((cast[i], 2, 14.0)); cause[1 - i] = Some((cast[i], 2)) }
                    Event::Hit { attacker, attack, .. } if *attack as usize == kinds[1] => { let i = *attacker as usize - 1; way[now].raw[i].push((now, 1, 5.0)); cause[1 - i] = Some((now, 1)) }
                    Event::WallSlam { attacker, .. } => { let i = *attacker as usize - 1; way[now].raw[i].push((now, 1, 15.0)); cause[1 - i] = Some((now, 1)) }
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
        if ways || once_only { every_way.push(way) }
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

    for q in 0..2 {
        let v: Vec<&Start> = started.iter().filter(|x| x.who == q).collect();
        println!("  {} setups: {:.2} begin a game, {:.1} ticks long; in these ticks and one more ours {:.1} and theirs {:.1} hp a game", ["our", "their"][q], v.len() as f64 / games as f64, v.iter().map(|x| x.ticks as f64).sum::<f64>() / v.len() as f64,
            v.iter().map(|x| x.early[0]).sum::<f64>() / games as f64, v.iter().map(|x| x.early[1]).sum::<f64>() / games as f64);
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

    // (--rows FILE: every tick in which both are free, for each fighter: game, tick, who, how far, both dashes, both steps' classes,
    // what is ready, both hp, power-ups, hp each takes in the next 12 ticks, in how many of these it was hit at all)
    if let Some(f) = word("--rows") {
        let mut v = String::new();
        for (n, g) in every_way.iter().enumerate() {
            let took = |t: usize, i: usize| g[t..].iter().take(12).enumerate().map(|(k, x)| 0.98f64.powi(k as i32) * x.raw[1 - i].iter().map(|h| h.2).sum::<f64>()).sum::<f64>();
            // (what was fired before this tick and hits later: seen on the board)
            let air = |t: usize, i: usize| g[t..].iter().take(12).enumerate().map(|(k, x)| 0.98f64.powi(k as i32) * x.raw[1 - i].iter().filter(|h| h.0 < t).map(|h| h.2).sum::<f64>()).sum::<f64>();
            for (t, s) in g.iter().enumerate().filter(|(_, s)| s.able && s.state == [0, 0]) {
                for i in 0..2 {
                    let bits = |i: usize| s.ready[i].iter().map(|x| if *x { "1" } else { "0" }).collect::<Vec<_>>().join(",");
                    v += &format!("{n},{t},{},{},{},{},{},{},{},{},{},{:.2},{:.2},{:.2},{:.2}\n", s.who[i], s.d, s.may[1 - i], s.may[i], bits(i), bits(1 - i), s.hp[i], s.hp[1 - i], s.lit as u8, took(t, i), took(t, 1 - i), air(t, i), air(t, 1 - i));
                }
            }
        }
        std::fs::write(f, v).unwrap();
        return;
    }
    let counted = once_only.then(|| once(&every_way, word("--from").map_or(0, |x| x.parse().unwrap())));
    if ways {
        along(&mut every_way, &rates);
        used(&every_way);
        account(&every_way);
        return;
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
        if elsewhere && counted.is_none() && args.iter().any(|a| a == "--nets") { p * (bring(q, (x[2] + HOLD * nets[q]) / (x[1] + HOLD)) - bring(q, nets[q])) / (1.0 - p) } else { 0.0 }
    }).collect()).collect()).collect();
    let mut paid = paid;
    if let Some(o) = &counted {
        paid["classes"] = classes(o);
        let hot = hot(o, &paid["classes"]);
        paid["hot"] = hot;
        for q in 0..2 { for k in 0..3 { for z in 0..CLASSES {
            let row = (0..MAY).fold([0f64; 2], |s, c| { let x = o.plain[q][k][c][z]; [s[0] + x[0], s[1] + x[1]] });
            // (`one` and `used` as before; the mean of a tick from the count of every hp)
            for c in 0..MAY { let x = o.plain[q][k][c][z]; rates[q][k][c][z][1] = (x[1] + 40.0 * row[1] / row[0].max(1.0)) / (x[0] + 40.0) }
        } } }
        by_state(o, &rates);
        if args.iter().any(|a| a == "--flow") {
            flow(o, &paid["classes"], &rates);
        }
    }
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
    let (mut each, mut fit) = (Vec::new(), Vec::new());
    // (how often each weapon is ready at a place, and how often it is used then; drawn to the class for any feet)
    let fits: Vec<Vec<Vec<Vec<[f64; 2]>>>> = counted.as_ref().map_or(Vec::new(), |o| (0..2).map(|q| (0..3).map(|k| (0..MAY).map(|c| (0..CLASSES).map(|z| {
        let row = (0..MAY).fold([0f64; 3], |s, c| { let (x, y) = (o.plain[q][k][c][z], o.fit[q][k][c][z]); [s[0] + x[0], s[1] + y[0], s[2] + y[1]] });
        let (x, y) = (o.plain[q][k][c][z], o.fit[q][k][c][z]);
        [(y[0] + 40.0 * row[1] / row[0].max(1.0)) / (x[0] + 40.0), (y[1] + 40.0 * row[2] / row[1].max(1.0)) / (y[0] + 40.0)]
    }).collect()).collect()).collect()).collect());
    for q in 0..2 {
        (0..3).for_each(|k| one.extend(bytes(&fill(q, k, 0))));
        (0..3).for_each(|k| used.extend(bytes(&fill(q, k, 2))));
        let three = [0, 1, 2].map(|k| fill(q, k, 1));
        three.iter().for_each(|x| each.extend(bytes(x)));
        if !fits.is_empty() {
            for z in 0..2 { for k in 0..3 { for a in 0..n { for t in 0..n {
                let d = chebyshev(m.tile(m.tiles[a]), m.tile(m.tiles[t]));
                for x in 0..w { fit.extend(if a == t { 0f32 } else { fits[q][k][may[x]][class_at(q, k, a, t, x, d)][z] as f32 }.to_le_bytes()) }
            } } } }
        }
        let extra = |i: usize| if counted.is_some() { if i / w / n == i / w % n { 70.0 } else { (band(chebyshev(m.tile(m.tiles[i / w / n]), m.tile(m.tiles[i / w % n]))) * MAY + may[i % w]) as f32 } } else if i / w / n == i / w % n { 0.0 } else { extra[q][far(chebyshev(m.tile(m.tiles[i / w / n]), m.tile(m.tiles[i / w % n])))][may[i % w]] as f32 };
        let more = |i: usize| if i / w / n == i / w % n { 0.0 } else { more[q][far(chebyshev(m.tile(m.tiles[i / w / n]), m.tile(m.tiles[i / w % n])))][may[i % w]] as f32 };
        mean.extend(bytes(&(0..n * n * w).map(|i| (three[0][i] + three[1][i] + three[2][i] + more(i)).max(0.0)).collect::<Vec<f32>>()));
        chance.extend(bytes(&(0..n * n * w).map(extra).collect::<Vec<f32>>()));
    }
    std::fs::write(format!("{}.f32", args[6]), one).unwrap();
    std::fs::write(format!("{}-mean.f32", args[6]), mean).unwrap();
    std::fs::write(format!("{}-used.f32", args[6]), used).unwrap();
    std::fs::write(format!("{}-weapons.f32", args[6]), each).unwrap();
    if !fit.is_empty() { std::fs::write(format!("{}-fit.f32", args[6]), fit).unwrap() }
    if elsewhere {
        std::fs::write(format!("{}-waiting.f32", args[6]), chance).unwrap();
    }
    std::fs::write(format!("{}.json", args[6]), serde_json::to_string_pretty(&json!({"map": args[0], "games": games, "them": them, "paid": paid, "counts": said})).unwrap()).unwrap();
}

fn ready_of(there: &[[[[f64; 7]; 2]; 6]; 2]) -> [f64; 2] {
    [0, 1].map(|q| { let c = (1..6).flat_map(|z| there[q][z]).fold([0.0; 2], |s, c| [s[0] + c[0], s[1] + c[2]]); c[1] / c[0] })
}

/// A tick of a game, each by the fighter who shoots.
struct Step {
    who: [usize; 2],
    /// both free, neither in a setup nor stunned
    both: bool,
    far: usize,
    lit: bool,
    hp: [f64; 2],
    /// how long the other's dash still takes, as `may_class`
    dash: [usize; 2],
    may: [usize; 2],
    at: [[Option<(usize, usize)>; 3]; 2],
    /// 0 free, 1 in a setup of its own, 2 the other can't move as it likes, 3 it can't itself
    state: [usize; 2],
    ready: [[bool; 3]; 2],
    used: [[bool; 3]; 2],
    /// how many ticks a setup of its own that begins here takes (0: none begins)
    begins: [usize; 2],
    /// by the state in which it was fired, and by the weapon
    took: [[[f64; 3]; 4]; 2],
    /// what hits in this tick: when it was fired, the weapon, the hp
    hits: [Vec<(usize, usize, f64)>; 2],
    /// both can move as the map has it, on two tiles; and by fighter
    able: bool,
    feet: [bool; 2],
    /// what slowed or stunned each last: when that was fired, the weapon
    cause: [Option<(usize, usize)>; 2],
    /// `hits`, each at the tick it was really fired
    raw: [Vec<(usize, usize, f64)>; 2],
    /// of a setup that begins here: its net, whether it was started
    nets: [f64; 2],
    made: [bool; 2],
    /// the net of the one that would be on with every weapon ready
    on_ready: [f64; 2],
    /// whether one is on with one weapon of its own, or of the other, waiting as it does and the rest ready (None: that one is ready)
    cold: [[[Option<bool>; 3]; 2]; 2],
    /// how long each still waits for gun, push and frost
    wait: [[usize; 3]; 2],
    half: usize,
    d: i32,
}

/// Every hp in one place. The ticks of a game are cut into pieces: each begins where both can move as the map has it and no setup is
/// under way, with a setup or without one, and goes on to the next such tick. What was fired in a setup's piece is that setup's; what
/// was fired in the first tick of another is that place's, by its weapon. In the other ticks of a piece one is slowed or stunned: what
/// hits him is the frost's or the push's that did it, what he hits the place's where he last stood free. All of it as seen from the
/// first tick of the piece, 0.98 for every tick until it hits.
struct Once {
    /// [who][how far][what the other may do]: ticks with no setup there with every weapon ready, in how many one begins all the same;
    /// ticks with one, in how many it begins
    begin: [[[[f64; 4]; MAY]; 7]; 2],
    /// `begin` in the ticks in which one weapon waits (gun, push, frost), the one who would start it's own and the other's; whether one
    /// is there is asked with that weapon as it is and the rest ready
    cold: Box<[[[[[[f64; 4]; MAY]; 7]; 3]; 2]; 2]>,
    /// how long each weapon still waits, by how far apart: in how many ticks
    waits: Box<[[[[f64; 16]; 7]; 3]; 2]>,
    /// `begin` in the ticks in which that weapon is ready
    warm: Box<[[[[[[f64; 4]; MAY]; 7]; 3]; 2]; 2]>,
    /// of the ticks of `plain`: in how many the weapon is ready, in how many of these it is used
    fit: Vec<[[[[f64; 2]; CLASSES]; MAY]; 3]>,
    /// [who][weapon][what the other may do][class]: pieces, hp
    plain: Vec<[[[[f64; 2]; CLASSES]; MAY]; 3]>,
    /// [who][how far][what the other may do]: pieces, what is lost of the time to come
    lost: [[[[f64; 2]; MAY]; 7]; 2],
    /// the setups: who, net, whether there with every weapon ready, made, how far, what the other may do, hp of [its owner, the other],
    /// how long until both are free again, what comes after it [owner, other] and what is usual with that hp
    setups: Vec<Piece>,
    /// every piece without a setup, for each fighter: who, how it stands (`kind_of`), its places by weapon, hp by weapon
    ticks: Vec<(usize, usize, [Option<(usize, usize)>; 3], [f64; 3])>,
    /// every piece in order: the game, its first tick, for each fighter its place in `begin`, how far, its cells by weapon, how long the
    /// other's dash takes, the net of its setup that begins and of the one there with every weapon ready, the hp the piece brought it
    flow: Vec<(usize, usize, i32, bool, [Going; 2])>,
}
#[derive(Clone, Copy)]
struct Going { who: usize, may: usize, dash: usize, at: [Option<(usize, usize)>; 3], begins: f64, ready: f64, hp: f64 }

struct Piece {
    who: usize,
    net: f64,
    ready: bool,
    made: bool,
    alone: bool,
    place: (usize, usize),
    d: i32,
    lit: bool,
    late: bool,
    hp: [f64; 2],
    long: usize,
    after: [f64; 2],
    usual: [f64; 2],
    cell: [usize; 2],
}

fn once(games: &[Vec<Step>], from: usize) -> Once {
    let cell = |s: &Step| [0, 1].map(|q| ((s.hp[s.who.iter().position(|x| *x == q).unwrap()] / 20.0) as usize).min(6));
    let mut usual: HashMap<[usize; 2], [f64; 3]> = HashMap::new();
    let mut o = Once { cold: Box::new([[[[[[0.0; 4]; MAY]; 7]; 3]; 2]; 2]), waits: Box::new([[[[0.0; 16]; 7]; 3]; 2]), warm: Box::new([[[[[[0.0; 4]; MAY]; 7]; 3]; 2]; 2]), fit: vec![[[[[0.0; 2]; CLASSES]; MAY]; 3]; 2], begin: [[[[0.0; 4]; MAY]; 7]; 2], plain: vec![[[[[0.0; 2]; CLASSES]; MAY]; 3]; 2], lost: [[[[0.0; 2]; MAY]; 7]; 2], setups: Vec::new(), ticks: Vec::new(), flow: Vec::new() };
    let (mut all, mut nowhere, mut plain_hp, mut setup_hp, mut before) = ([0f64; 2], [0f64; 2], [0f64; 2], [0f64; 2], [0f64; 2]);
    let mut early = [0f64; 2];
    let (mut pieces, mut plain_ticks, mut in_setups) = (0usize, 0usize, 0usize);
    for (game, g) in games.iter().enumerate() {
        // the piece each tick is in: its first tick
        let mut piece = vec![usize::MAX; g.len()];
        let (mut now, mut end) = (usize::MAX, [0usize; 2]);
        for t in 0..g.len() {
            let under_way = (0..2).any(|i| t < end[i]);
            if g[t].able && !under_way { now = t }
            (0..2).for_each(|i| if g[t].begins[i] > 0 { end[i] = end[i].max(t + g[t].begins[i] + 1) });
            piece[t] = now;
        }
        let begins = |p: usize| g[p].begins[0] > 0 || g[p].begins[1] > 0;
        // (what each piece brought each fighter)
        let mut of = vec![[0f64; 2]; g.len()];
        let mut by_weapon = vec![[[0f64; 3]; 2]; g.len()];
        for (t, s) in g.iter().enumerate() {
            for i in 0..2 {
                for (f, k, hp) in &s.raw[i] {
                    all[s.who[i]] += hp;
                    let (mut f, mut k) = (*f, *k);
                    // (back to what holds the other)
                    for _ in 0..20 {
                        if piece[f] == usize::MAX || piece[f] == f || begins(piece[f]) || g[f].feet[1 - i] { break }
                        let Some((c, w)) = g[f].cause[1 - i] else { break };
                        if c >= f { break }
                        (f, k) = (c, w);
                    }
                    let p = piece[f];
                    if p == usize::MAX { nowhere[s.who[i]] += hp; continue }
                    let worth = hp * 0.98f64.powi((t - p) as i32);
                    of[p][i] += worth;
                    if p < from { early[s.who[i]] += hp; continue }
                    if begins(p) { setup_hp[s.who[i]] += hp; continue }
                    plain_hp[s.who[i]] += hp;
                    by_weapon[p][i][k] += worth;
                    match g[p].at[i][k] { Some((c, z)) => o.plain[s.who[i]][k][c][z][1] += worth, None => before[s.who[i]] += hp }
                }
            }
        }
        let mut sum = [0f64; 2];
        let mut next = g.len();
        for p in (0..g.len()).rev().filter(|p| piece[*p] == *p) {
            let (s, long) = (&g[p], next - p);
            sum = sum.map(|x| x * 0.98f64.powi(long as i32));
            if p < from { sum = [0, 1].map(|i| sum[i] + of[p][i]); next = p; continue }
            pieces += 1;
            o.flow.push((game, p, s.d, s.lit, [0, 1].map(|i| Going { who: s.who[i], may: s.may[i], dash: s.dash[i], at: s.at[i], begins: if s.begins[i] > 0 { s.nets[i].max(0.01) } else { 0.0 }, ready: s.on_ready[i], hp: of[p][i] })));
            for i in 0..2 {
                let c = &mut o.begin[s.who[i]][band(s.d)][s.may[i]];
                let z = if s.on_ready[i] > 0.0 { 2 } else { 0 };
                c[z] += 1.0;
                c[z + 1] += (s.begins[i] > 0) as u8 as f64;
                for k in 0..3 {
                    o.waits[s.who[i]][k][band(s.d)][s.wait[i][k].min(15)] += 1.0;
                    for whose in 0..2 {
                        let Some(on) = s.cold[i][whose][k] else {
                            let c = &mut o.warm[s.who[i]][whose][k][band(s.d)][s.may[i]];
                            c[z] += 1.0;
                            c[z + 1] += (s.begins[i] > 0) as u8 as f64;
                            continue
                        };
                        let (c, z) = (&mut o.cold[s.who[i]][whose][k][band(s.d)][s.may[i]], 2 * on as usize);
                        c[z] += 1.0;
                        c[z + 1] += (s.begins[i] > 0) as u8 as f64;
                    }
                }
            }
            if begins(p) {
                in_setups += long;
                for i in (0..2).filter(|i| s.begins[*i] > 0) {
                    let q = s.who[i];
                    o.setups.push(Piece { who: q, net: s.nets[i], ready: s.on_ready[i] > 0.0, made: s.made[i], alone: s.begins[1 - i] == 0, place: (band(s.d), s.may[i]), d: s.d, lit: s.lit, late: p >= 60, hp: [of[p][i], of[p][1 - i]], long, after: [sum[i], sum[1 - i]], cell: cell(s), usual: [0.0; 2] });
                }
            } else {
                plain_ticks += 1;
                // (who holds the other after it: whose hold it is; both: the one who shot first)
                let held = (p + 1 < next).then(|| { let x = &g[p + 1]; if !x.feet[1] { 0 } else { 1 } });
                for i in 0..2 {
                    o.ticks.push((s.who[i], (s.lit as usize) + 2 * (s.hp[0].min(s.hp[1]) < 70.0) as usize + 4 * (p >= 60) as usize, s.at[i], by_weapon[p][i]));
                    let l = &mut o.lost[s.who[i]][band(s.d)][s.may[i]];
                    l[0] += 1.0;
                    if held == Some(i) { l[1] += 1.0 - 0.98f64.powi(long as i32 - 1) }
                    for k in 0..3 { if let Some((c, z)) = s.at[i][k] {
                        o.plain[s.who[i]][k][c][z][0] += 1.0;
                        if s.wait[i][k] == 0 { let f = &mut o.fit[s.who[i]][k][c][z]; f[0] += 1.0; f[1] += s.used[i][k] as u8 as f64 }
                    } }
                }
            }
            sum = [0, 1].map(|i| sum[i] + of[p][i]);
            let u = usual.entry(cell(s)).or_default();
            *u = [u[0] + 1.0, u[1] + sum[s.who.iter().position(|x| *x == 0).unwrap()], u[2] + sum[s.who.iter().position(|x| *x == 1).unwrap()]];
            next = p;
        }
    }
    // (what is usual: from any piece with as much hp left on both sides)
    for x in &mut o.setups { let u = usual[&x.cell]; x.usual = [u[1 + x.who] / u[0], u[2 - x.who] / u[0]] }
    let n = games.len() as f64;
    println!("  before tick {from}: ours {:.1} hp a game, theirs {:.1}", early[0] / n, early[1] / n);
    println!("  every hp once: ours {:.1} hp a game, in setups {:.1}, at a place {:.1} (without a class {:.1}), before both were free {:.1}; theirs {:.1}, {:.1}, {:.1} ({:.1}), {:.1}; {:.1} pieces a game, {:.1} without a setup, {:.1} ticks a game in setups", all[0] / n, setup_hp[0] / n, plain_hp[0] / n, before[0] / n, nowhere[0] / n,
        all[1] / n, setup_hp[1] / n, plain_hp[1] / n, before[1] / n, nowhere[1] / n, pieces as f64 / n, plain_ticks as f64 / n, in_setups as f64 / n);
    for q in 0..2 {
        for ready in [true, false] {
            for made in [true, false] {
                let v: Vec<&Piece> = o.setups.iter().filter(|x| x.who == q && x.ready == ready && x.made == made).collect();
                let mean = |f: &dyn Fn(&Piece) -> f64| v.iter().map(|x| f(x)).sum::<f64>() / v.len().max(1) as f64;
                println!("  {} setup {}, {}: {:.2} a game, net {:.1}; its owner {:.1} hp, the other {:.1}, until both are free {:.1} ticks; after it {:.1} and {:.1}, usual {:.1} and {:.1}", ["our", "their"][q], if ready { "there with every weapon ready" } else { "on as a weapon waits" }, if made { "started" } else { "not started" },
                    v.len() as f64 / n, mean(&|x| x.net), mean(&|x| x.hp[0]), mean(&|x| x.hp[1]), mean(&|x| x.long as f64), mean(&|x| x.after[0]), mean(&|x| x.after[1]), mean(&|x| x.usual[0]), mean(&|x| x.usual[1]));
                for z in 0..4 {
                    for (from, to) in [(0, 1), (2, 5), (6, 9)] {
                        let v: Vec<&&Piece> = v.iter().filter(|x| x.place.0 == z && (from..=to).contains(&x.place.1)).collect();
                        let mean = |f: &dyn Fn(&Piece) -> f64| v.iter().map(|x| f(x)).sum::<f64>() / v.len().max(1) as f64;
                        println!("      {} or less, the other may {from} to {to}: {} times, net {:.1}; its owner {:.1} hp, the other {:.1}, {:.1} ticks; after it {:.1} and {:.1}, usual {:.1} and {:.1}", BANDS[z], v.len(), mean(&|x| x.net), mean(&|x| x.hp[0]), mean(&|x| x.hp[1]), mean(&|x| x.long as f64), mean(&|x| x.after[0]), mean(&|x| x.after[1]), mean(&|x| x.usual[0]), mean(&|x| x.usual[1]));
                    }
                }
            }
        }
        for (lo, hi) in [(5.0, 8.0), (8.0, 12.0), (12.0, 20.0), (20.0, 99.0)] {
            for z in 0..3 {
                let v: Vec<&Piece> = o.setups.iter().filter(|x| x.who == q && x.late && x.alone && x.net >= lo && x.net < hi && x.place.0 == z).collect();
                let part = |f: &dyn Fn(&Piece) -> bool| v.iter().filter(|x| f(x)).count() as f64 / v.len().max(1) as f64;
                let mean = |f: &dyn Fn(&Piece) -> f64| v.iter().map(|x| f(x)).sum::<f64>() / v.len().max(1) as f64;
                let (taken, left): (Vec<&&Piece>, Vec<&&Piece>) = v.iter().partition(|x| x.made);
                let hp = |v: &[&&Piece]| v.iter().map(|x| (x.hp[0] - x.hp[1]) as f64).sum::<f64>() / v.len().max(1) as f64;
                println!("  {} setups worth {lo:.0} to {hi:.0}, {} tiles or less: {} times, started {:.2}; its owner got {:.1}, the other {:.1} ({:+.1} where started, {:+.1} where not); sure of {:.1}", ["the others'", "songbird's"][q], BANDS[z], v.len(), part(&|x| x.made), mean(&|x| x.hp[0] as f64), mean(&|x| x.hp[1] as f64), hp(&taken), hp(&left), mean(&|x| x.net as f64));
            }
        }
        for z in 0..5 { println!("  {} hold on the other, {} or less: a tick there loses {:.4?} of the time to come, by what he may do", ["our", "their"][q], BANDS[z], (0..MAY).map(|c| { let x = o.lost[q][z][c]; x[1] / x[0].max(1.0) }).collect::<Vec<_>>()); }
        for k in 0..3 {
            for c in 0..MAY {
                let x = o.plain[q][k][c].iter().fold([0.0; 2], |s, x| [s[0] + x[0], s[1] + x[1]]);
                print!("{}{:.3}", if c == 0 { format!("  {} {} hp a tick without a setup, by what the other may do: ", ["our", "their"][q], NAMES[k]) } else { " ".into() }, x[1] / x[0].max(1.0));
            }
            println!();
        }
    }
    o
}

/// For a table with one weapon waiting: how often a setup begins then (`Classes::P` and `READY`, [who][whose weapon: its own, the
/// other's][weapon][kind], drawn to the ones for all ticks), and how often that weapon waits how long ([who][weapon][how far]).
fn hot(o: &Once, all: &serde_json::Value) -> serde_json::Value {
    const HOLD: f64 = 20.0;
    let begin: Vec<Vec<Vec<Vec<[f64; 2]>>>> = (0..2).map(|q| (0..2).map(|whose| (0..3).map(|k| {
        let mut rows: Vec<[f64; 2]> = (0..7).flat_map(|z| (0..MAY).map(move |c| (z, c))).map(|(z, c)| {
            let x = o.cold[q][whose][k][z][c];
            [0, 1].map(|i| (x[2 * i + 1] + HOLD * all["of"][q][z * MAY + c][i].as_f64().unwrap()) / (x[2 * i] + HOLD))
        }).collect();
        rows.push([0.0, 1.0]);
        for z in 0..4 {
            let s = (0..MAY).fold([0f64; 4], |s, c| std::array::from_fn(|i| s[i] + o.cold[q][whose][k][z][c][i]));
            let b = (0..MAY).fold([0f64; 4], |s, c| std::array::from_fn(|i| s[i] + o.begin[q][z][c][i]));
            println!("    {} or less, {} setups while {} {} waits: {:.0} ticks, one there in {:.3} and of these begun {:.2}, else begun in {:.4}; in all ticks {:.3}, {:.2}, {:.4}", BANDS[z], ["our", "their"][q], ["our", "their"][q ^ whose], NAMES[k],
                s[0] + s[2], s[2] / (s[0] + s[2]).max(1.0), s[3] / s[2].max(1.0), s[1] / s[0].max(1.0), b[2] / (b[0] + b[2]).max(1.0), b[3] / b[2].max(1.0), b[1] / b[0].max(1.0));
        }
        rows
    }).collect()).collect()).collect();
    let waits: Vec<Vec<Vec<Vec<f64>>>> = (0..2).map(|q| (0..3).map(|k| (0..7).map(|z| {
        let v = o.waits[q][k][z];
        let n: f64 = v.iter().sum();
        println!("    {} or less, {} {} waits 0, 1, .. ticks: {:.3?}", BANDS[z], ["our", "their"][q], NAMES[k], v.map(|x| x / n.max(1.0)));
        v.iter().map(|x| x / n.max(1.0)).collect()
    }).collect()).collect()).collect();
    let warm: Vec<Vec<Vec<Vec<[f64; 2]>>>> = (0..2).map(|q| (0..2).map(|whose| (0..3).map(|k| {
        let mut rows: Vec<[f64; 2]> = (0..7).flat_map(|z| (0..MAY).map(move |c| (z, c))).map(|(z, c)| {
            let x = o.warm[q][whose][k][z][c];
            [0, 1].map(|i| (x[2 * i + 1] + HOLD * all["of"][q][z * MAY + c][i].as_f64().unwrap()) / (x[2 * i] + HOLD))
        }).collect();
        rows.push([0.0, 1.0]);
        rows
    }).collect()).collect()).collect();
    json!({"begin": begin, "warm": warm, "waits": waits})
}

/// From places with a weapon owner so far away and the other's dash ready, near or far off: what the next 14 ticks brought him, piece by
/// piece where the two really went, against what the table pays at these places.
fn flow(o: &Once, all: &serde_json::Value, rates: &[[[[[f64; 3]; CLASSES]; MAY]; 3]]) {
    let get = |q: usize, z: usize, c: usize, i: usize| all["of"][q][z * MAY + c][i].as_f64().unwrap();
    let slope = |q: usize, i: usize| all["slope"][q][i].as_f64().unwrap();
    let mut v: Vec<_> = o.flow.iter().collect();
    v.sort_by_key(|x| (x.0, x.1));
    // (what a piece should bring fighter i: where nothing begins, where a setup does; and how likely one was to begin)
    let paid = |d: i32, g: &[Going; 2], i: usize| -> [f64; 3] {
        let (x, y) = (&g[i], &g[1 - i]);
        let z = band(d);
        let plain = (0..3).map(|k| x.at[k].map_or(0.0, |(c, z)| rates[x.who][k][c][z][1])).sum::<f64>();
        let own = if x.begins > 0.0 {
            let n = x.begins;
            get(x.who, z, x.may, 4) + slope(x.who, 0) * n.min(slope(x.who, 2)) + slope(x.who, 1) * (n - slope(x.who, 2)).max(0.0)
        } else if y.begins > 0.0 { get(y.who, z, y.may, 5) } else { plain };
        [plain, own, get(x.who, z, x.may, if x.ready > 0.0 { 1 } else { 0 })]
    };
    const LAGS: [usize; 6] = [1, 3, 6, 9, 14, 20];
    for q in 0..2 { for (name, dash) in [("ready", 0..1), ("back in 1 to 6", 1..3), ("back in 7 and more", 3..5)] { for (lo, hi) in [(1, 2), (3, 4), (5, 6), (7, 9)] {
        let (mut n, mut s) = (0.0, [[0f64; 9]; 6]);
        for (k, (game, t, d, lit, g)) in v.iter().map(|x| (x.0, x.1, x.2, x.3, &x.4)).enumerate() {
            for i in (0..2).filter(|i| !lit && g[*i].who == q && dash.contains(&g[*i].dash) && g[1 - *i].dash == 0 && (lo..=hi).contains(&d)) {
                n += 1.0;
                for (_, u, d, _, h) in v[k..].iter().take_while(|x| x.0 == game && x.1 < t + LAGS[5]) {
                    let l = LAGS.iter().position(|l| u - t < *l).unwrap();
                    let (f, p, x) = (0.98f64.powi((u - t) as i32), paid(*d, h, i), &h[i]);
                    let begun = h[0].begins > 0.0 || h[1].begins > 0.0;
                    let w = &mut s[l];
                    w[0] += f * x.hp; w[1] += f * p[1];
                    if begun { w[2] += f * x.hp; w[3] += f * p[1] } else { w[4] += f * x.hp; w[5] += f * p[0] }
                    w[6] += (x.begins > 0.0) as u8 as f64; w[7] += p[2]; w[8] += 1.0;
                }
            }
        }
        let of = |i: usize| s.iter().map(|x| x[i] / n).collect::<Vec<f64>>();
        let sum = |i: usize, to: usize| of(i)[..to].iter().sum::<f64>();
        println!("  {} at {lo} to {hi} tiles, the other's dash {name}: {n:.0} times; hp in ticks 0, 1-2, 3-5, 6-8, 9-13: really {:.2} = {:.2?}, paid {:.2} = {:.2?}; setups {:.2} / {:.2}, the rest {:.2} / {:.2}; begun {:.3} / {:.3}", ["the others", "songbird"][q],
            sum(0, 5), &of(0)[..5], sum(1, 5), &of(1)[..5], sum(2, 5), sum(3, 5), sum(4, 5), sum(5, 5), sum(6, 5), sum(7, 5));
    } } }
}

/// The rates against what really came, by how the two stand: whether anyone has a power-up, how much hp is left, how late it is.
fn by_state(o: &Once, rates: &[[[[[f64; 3]; CLASSES]; MAY]; 3]]) {
    for q in 0..2 {
        for late in 0..2 { for low in 0..2 { for lit in 0..2 {
            let mut s = [[0f64; 2]; 3];
            let mut n = 0.0;
            for x in o.ticks.iter().filter(|x| x.0 == q && x.1 == lit + 2 * low + 4 * late) { n += 1.0; for k in 0..3 { let (c, z) = x.2[k].unwrap(); s[k] = [s[k][0] + x.3[k], s[k][1] + rates[q][k][c][z][1]]; } }
            println!("  {} {}, {}, {}: {n:.0} ticks without a setup; gun really {:.4} a tick, by the rates {:.4}; push {:.4}, {:.4}; frost {:.4}, {:.4}", ["our", "their"][q], if late == 1 { "from tick 60 on" } else { "before tick 60" }, if low == 1 { "one under 70 hp" } else { "both 70 hp or more" }, if lit == 1 { "with a power-up on" } else { "no power-up on" }, s[0][0] / n, s[0][1] / n, s[1][0] / n, s[1][1] / n, s[2][0] / n, s[2][1] / n);
        } } }
    }
}

/// What a tick brings by the kind of place, from `once`, as the table is told (`victris_movegpu::Classes`; 7 times 10 kinds, how far
/// and what the other may do, and one for nothing), each drawn to the ones as far apart.
fn classes(o: &Once) -> serde_json::Value {
    const HOLD: f64 = 20.0;
    let mut slopes = Vec::new();
    let mut after = Vec::new();
    let of: Vec<Vec<[f64; 8]>> = (0..2).map(|q| {
        // (ours: those that were started)
        let v: Vec<&Piece> = o.setups.iter().filter(|x| x.who == q && (q == 1 || x.made)).collect();
        // what it brings its owner: a line for every kind of place, all as steep, bent at 12
        const BEND: f64 = 12.0;
        let parts = |x: &Piece| [x.net.min(BEND), (x.net - BEND).max(0.0)];
        let (mut n, mut mean) = ([[0f64; MAY]; 7], [[[0f64; 3]; MAY]; 7]);
        for x in &v { let (z, c) = x.place; n[z][c] += 1.0; let p = parts(x); (0..3).for_each(|i| mean[z][c][i] += [p[0], p[1], x.hp[0]][i]); }
        let mut a = [0f64; 5];
        for x in &v {
            let (z, c) = x.place;
            let p = parts(x);
            let d = [0, 1, 2].map(|i| [p[0], p[1], x.hp[0]][i] - mean[z][c][i] / n[z][c]);
            a = [a[0] + d[0] * d[0], a[1] + d[0] * d[1], a[2] + d[1] * d[1], a[3] + d[0] * d[2], a[4] + d[1] * d[2]];
        }
        let det = a[0] * a[2] - a[1] * a[1];
        let s = [(a[3] * a[2] - a[4] * a[1]) / det, (a[4] * a[0] - a[3] * a[1]) / det];
        println!("  {} setups: a hp more of the net brings {:.2} hp up to {BEND}, {:.2} over it", ["our", "their"][q], s[0], s[1]);
        slopes.push([s[0], s[1], BEND]);
        let total = |f: &dyn Fn(&Piece) -> f64| v.iter().map(|x| f(x)).sum::<f64>();
        after.push([0, 1].map(|i| total(&|x| x.after[i]) / total(&|x| x.usual[i])));
        // (mean of `f` over the pieces `is`, by place, drawn to those as far apart, these to all)
        let drawn = |is: &dyn Fn(&Piece) -> bool, f: &dyn Fn(&Piece) -> f64| -> [[f64; MAY]; 7] {
            let of = |is: &dyn Fn(&Piece) -> bool| v.iter().filter(|x| is(x)).fold([0f64; 2], |s, x| [s[0] + 1.0, s[1] + f(x)]);
            let all = of(is);
            std::array::from_fn(|z| {
                let row = of(&|x| is(x) && x.place.0 == z);
                let row = (row[1] + HOLD * all[1] / all[0].max(1.0)) / (row[0] + HOLD);
                std::array::from_fn(|c| { let x = of(&|x| is(x) && x.place == (z, c)); (x[1] + HOLD * row) / (x[0] + HOLD) })
            })
        };
        let left = |x: &Piece| { let p = parts(x); x.hp[0] - s[0] * p[0] - s[1] * p[1] };
        // (both kinds of setup are off this line by as much where they begin: said below)
        let base = drawn(&|_| true, &left);
        for ready in [true, false] {
            let (mut k, mut off, mut far) = (0.0, 0.0, [[0f64; 2]; 7]);
            for x in v.iter().filter(|x| x.ready == ready) { let d = left(x) - base[x.place.0][x.place.1]; k += 1.0; off += d; far[x.place.0] = [far[x.place.0][0] + 1.0, far[x.place.0][1] + d]; }
            println!("    those {}: {:.2} off this line on average; by how far {:.2?}", if ready { "there with every weapon ready" } else { "that wait for one" }, off / k, far.map(|x| x[1] / x[0].max(1.0)));
        }
        for d in 1..8 {
            for (from, to) in [(0, 1), (2, 5), (6, 9)] {
                let u: Vec<&&Piece> = v.iter().filter(|x| x.d == d && (from..=to).contains(&x.place.1)).collect();
                if u.len() < 20 { continue }
                let mean = |f: &dyn Fn(&Piece) -> f64| u.iter().map(|x| f(x)).sum::<f64>() / u.len() as f64;
                println!("    {d} apart, the other may {from} to {to}: {} times, net {:.1}, its owner {:.1} hp, the other {:.1}; {:+.2} off the line", u.len(), mean(&|x| x.net), mean(&|x| x.hp[0]), mean(&|x| x.hp[1]), mean(&|x| left(x) - base[x.place.0][x.place.1]));
            }
        }
        for (lo, hi) in [(5.0, 8.0), (8.0, 12.0), (12.0, 20.0), (20.0, 99.0)] {
            for d in [1..3, 3..9] {
                let u: Vec<&&Piece> = v.iter().filter(|x| x.net >= lo && x.net < hi && d.contains(&x.d)).collect();
                let mean = |f: &dyn Fn(&Piece) -> f64| u.iter().map(|x| f(x)).sum::<f64>() / u.len().max(1) as f64;
                println!("    worth {lo:.0} to {hi:.0}, {} tiles apart: {} times; its owner really got {:.1} hp, the table pays {:.1}", if d.start == 1 { "1 or 2" } else { "3 to 8" }, u.len(), mean(&|x| x.hp[0]), mean(&|x| x.hp[0] - left(x) + base[x.place.0][x.place.1]));
            }
        }
        for lit in [false, true] { for late in [false, true] {
            let u: Vec<&&Piece> = v.iter().filter(|x| x.lit == lit && x.late == late).collect();
            println!("    {}, {}: {} times, {:+.2} off the line", if lit { "with a power-up on" } else { "no power-up on" }, if late { "from tick 60 on" } else { "before tick 60" }, u.len(), u.iter().map(|x| left(x) - base[x.place.0][x.place.1]).sum::<f64>() / u.len().max(1) as f64);
        } }
        let own = drawn(&|x| !x.ready, &|x| x.hp[0]);
        let cost = drawn(&|x| !x.ready && x.alone, &|x| x.hp[1]);
        let ready_cost = drawn(&|x| x.alone, &|x| x.hp[1]);
        let long = drawn(&|_| true, &|x| x.long as f64);
        let share = |z: usize, c: usize, at: usize| {
            let sum = |f: &dyn Fn(usize, usize) -> bool| (0..7).flat_map(|z| (0..MAY).map(move |c| (z, c))).filter(|(z, c)| f(*z, *c)).fold([0f64; 2], |s, (z, c)| { let x = o.begin[q][z][c]; [s[0] + x[at], s[1] + x[at + 1]] });
            let (all, row, x) = (sum(&|_, _| true), sum(&|y, _| y == z), sum(&|y, d| (y, d) == (z, c)));
            // (nowhere near a setup: none, whatever the rest says)
            let row = if row[0] > 200.0 { row[1] / row[0] } else { all[1] / all[0] };
            (x[1] + HOLD * row) / (x[0] + HOLD)
        };
        let mut rows: Vec<[f64; 8]> = (0..7).flat_map(|z| (0..MAY).map(move |c| (z, c))).map(|(z, c)| {
            let row = o.lost[q][z].iter().fold([0f64; 2], |s, x| [s[0] + x[0], s[1] + x[1]]);
            let l = o.lost[q][z][c];
            [share(z, c, 0), share(z, c, 2), own[z][c], cost[z][c], base[z][c], ready_cost[z][c], (l[1] + 50.0 * row[1] / row[0].max(1.0)) / (l[0] + 50.0), long[z][c]]
        }).collect();
        for (i, r) in rows.iter().enumerate().take(40) { println!("    {} or less, the other may {}: begins {:.3} as a weapon waits, {:.2} of those there; these bring {:.1} and cost {:.1}; {:+.1} on top of the net, cost {:.1}; lost {:.4}; {:.1} ticks", BANDS[i / MAY], i % MAY, r[0], r[1], r[2], r[3], r[4], r[5], r[6], r[7]); }
        rows.push([0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
        rows
    }).collect();
    println!("  after a setup, of what is usual, its owner and the other: ours {:.2?}, theirs {:.2?}", after[0], after[1]);
    json!({"of": of, "slope": slopes, "after": after})
}

/// Where every hp of the games goes: by how the shooter stood when it fired, and whether it hit in the ticks of a setup of its own, of
/// the other's, or of none.
fn account(games: &[Vec<Step>]) {
    for q in 0..2 {
        let mut c = [[0f64; 4]; 4];
        let mut ticks = [[0f64; 4]; 4];
        for g in games {
            // (as `early` counts: the ticks of a setup and one more)
            let mut within = vec![[false; 2]; g.len()];
            for t in 0..g.len() { for i in 0..2 { if g[t].begins[i] > 0 { (t..g.len().min(t + g[t].begins[i] + 1)).for_each(|x| within[x][i] = true) } } }
            for (t, s) in g.iter().enumerate() {
                let i = if s.who[0] == q { 0 } else { 1 };
                let w = within[t][i] as usize + 2 * within[t][1 - i] as usize;
                ticks[s.state[i]][w] += 1.0;
                for h in &s.hits[i] { c[g[h.0].state[i]][w] += h.2 }
            }
        }
        for (z, name) in ["free", "in a setup of its own", "at one slowed or stunned", "slowed or stunned itself"].iter().enumerate() {
            println!("  {} hp a game fired while {name:<26}: hit in no setup {:.1}, in its own {:.1}, in the other's {:.1}, in both {:.1}; ticks a game {:.1} {:.1} {:.1} {:.1}", ["our", "their"][q], c[z][0] / games.len() as f64, c[z][1] / games.len() as f64, c[z][2] / games.len() as f64, c[z][3] / games.len() as f64,
                ticks[z][0] / games.len() as f64, ticks[z][1] / games.len() as f64, ticks[z][2] / games.len() as f64, ticks[z][3] / games.len() as f64);
        }
    }
}

/// What using a weapon was worth in the games: the hp of the 12 and of the 24 ticks from there on, the shooter's less the other's,
/// against ticks in which it was just as ready, from as far, at as good an aim and with the other's dash as far off, and was not used.
fn used(games: &[Vec<Step>]) {
    let sums: Vec<Vec<[[f64; 2]; 2]>> = games.iter().map(|g| (0..g.len()).map(|t| [12, 24].map(|n| [0, 1].map(|i| g[t..].iter().take(n).enumerate().map(|(k, x)| 0.98f64.powi(k as i32) * x.hits[i].iter().map(|h| h.2).sum::<f64>()).sum::<f64>()))).collect()).collect();
    for q in 0..2 {
        for k in 0..3 {
            // by the class alike: [not used, used]: how many, own hits of it, both spans
            type Row = (usize, bool, f64, [f64; 2]);
            let mut alike: HashMap<(usize, usize, usize, [bool; 2]), Vec<Row>> = HashMap::new();
            for (n, g) in games.iter().enumerate() {
                for (t, s) in g.iter().enumerate() {
                    let i = if s.who[0] == q { 0 } else { 1 };
                    if !s.both || s.lit || s.state != [0, 0] || !s.ready[i][k] || s.hp[0].min(s.hp[1]) < 50.0 { continue }
                    let z = s.at[i][k].unwrap().1;
                    let did = g[t].used[i][k];
                    let other = [0, 1, 2].iter().filter(|x| **x != k).map(|x| s.ready[i][*x]).collect::<Vec<_>>();
                    let own: f64 = g[t..].iter().take(24).enumerate().map(|(d, x)| 0.98f64.powi(d as i32) * x.hits[i].iter().filter(|h| h.0 == t && h.1 == k).map(|h| h.2).sum::<f64>()).sum();
                    alike.entry((s.far, s.dash[i], z, [other[0], other[1]])).or_default().push((n, did, if did { own } else { 0.0 }, [0, 1].map(|y| sums[n][t][y][i] - sums[n][t][y][1 - i])));
                }
            }
            for (far, dash) in [(None, None), (Some(0), None), (Some(1), None), (Some(2), None), (Some(3), None), (None, Some(0..=2)), (None, Some(3..=4)), (Some(0), Some(3..=4)), (Some(1), Some(3..=4)), (Some(2), Some(3..=4))] {
                // (each class weighs as many as were used in it; what a class gives away is its own mean)
                let (mut n, mut own, mut more, mut by) = (0.0, 0.0, [0.0; 2], HashMap::<usize, [f64; 2]>::new());
                for ((f, d, _, _), v) in &alike {
                    if far.is_some_and(|x| x != *f) || dash.as_ref().is_some_and(|x| !x.contains(d)) { continue }
                    let (yes, no): (Vec<&Row>, Vec<&Row>) = v.iter().partition(|x| x.1);
                    if yes.is_empty() || no.len() < 5 { continue }
                    let mean = |v: &[&Row], y: usize| v.iter().map(|x| x.3[y]).sum::<f64>() / v.len() as f64;
                    n += yes.len() as f64;
                    own += yes.iter().map(|x| x.2).sum::<f64>();
                    for y in 0..2 {
                        let m = mean(&no, y);
                        more[y] += (mean(&yes, y) - m) * yes.len() as f64;
                        yes.iter().for_each(|x| by.entry(x.0).or_default()[y] += x.3[y] - mean(&yes, y));
                        no.iter().for_each(|x| by.entry(x.0).or_default()[y] -= (x.3[y] - m) * yes.len() as f64 / no.len() as f64);
                    }
                }
                let wide = [0, 1].map(|y| by.values().map(|x| x[y] * x[y]).sum::<f64>().sqrt() / n);
                println!("  {} {} used {n:.0} times, {}, {}: its own hit {:.2} hp; all in all better by {:.2} (+-{:.2}) after 12 ticks, {:.2} (+-{:.2}) after 24", ["our", "their"][q], NAMES[k],
                    far.map_or("any distance".into(), |x| format!("{} or less", FAR[x])), dash.map_or("any dash".into(), |x| if *x.start() == 0 { "the other's dash back within 6".to_string() } else { "7 or more".to_string() }), own / n, more[0] / n, wide[0], more[1] / n, wide[1]);
            }
        }
    }
}

/// The 12 ticks from every tick in which both are free: what single shots really brought by the ticks they were fired in, against the
/// rates of the places they were fired from, by how far apart the two are to begin with and how long the other's dash takes then.
fn along(games: &mut [Vec<Step>], rates: &[[[[[f64; 3]; CLASSES]; MAY]; 3]]) {
    const AHEAD: usize = 12;
    for g in games.iter_mut() {
        for t in 0..g.len() {
            for i in 0..2 {
                for (f, k, hp) in g[t].hits[i].clone() {
                    let z = g[f].state[i];
                    g[f].took[i][z][k] += hp * 0.98f64.powi((t - f) as i32);
                }
            }
        }
    }
    for q in 0..2 {
        for far in 0..3 {
            for dash in 0..5 {
                // boards; ticks free; by weapon: ready, by the rates, by the rates of a ready tick, really; then really by the other states
                let (mut n, mut free, mut by) = (0.0, 0.0, [[0f64; 4]; 3]);
                let mut other = [[0f64; 3]; 4];
                let mut ticks = [0f64; 4];
                for g in games.iter() {
                    for t in 0..g.len() {
                        let s = &g[t];
                        let Some(i) = (0..2).find(|i| s.who[*i] == q) else { continue };
                        if !s.both || s.lit || s.far != far || s.dash[i] != dash || s.hp[0].min(s.hp[1]) < 70.0 { continue }
                        n += 1.0;
                        for (k, x) in g[t..].iter().take(AHEAD).enumerate() {
                            let w = 0.98f64.powi(k as i32);
                            ticks[x.state[i]] += 1.0;
                            (0..4).for_each(|z| (0..3).for_each(|y| other[z][y] += w * x.took[i][z][y]));
                            if x.state[i] != 0 { continue }
                            free += 1.0;
                            for y in 0..3 {
                                let (c, z) = x.at[i][y].unwrap();
                                let r = &rates[q][y][c][z];
                                let is = x.ready[i][y] as u8 as f64;
                                by[y] = [by[y][0] + is, by[y][1] + w * r[1], by[y][2] + w * is * r[0], by[y][3] + w * x.took[i][0][y]];
                            }
                        }
                    }
                }
                let line: Vec<String> = (0..3).map(|y| format!("{} ready {:.2}: {:.2} by the rates, {:.2} by them and what is ready, really {:.2}", NAMES[y], by[y][0] / free, by[y][1] / n, by[y][2] / n, by[y][3] / n)).collect();
                println!("  {} shoot, {} or less apart, the other's dash {}: {n:.0} boards, {:.1} of 12 ticks free, {:.1} in a setup of its own, {:.1} the other stunned or slowed, {:.1} itself; {}; from a setup {:.2} {:.2} {:.2}, at a stunned or slowed one {:.2} {:.2} {:.2}, itself so {:.2}",
                    ["we", "they"][q], FAR[far], ["ready", "1 to 3", "4 to 6", "7 to 9", "just used"][dash], free / n, ticks[1] / n, ticks[2] / n, ticks[3] / n, line.join("; "), other[1][0] / n, other[1][1] / n, other[1][2] / n, other[2][0] / n, other[2][1] / n, other[2][2] / n, other[3].iter().sum::<f64>() / n);
            }
        }
    }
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
