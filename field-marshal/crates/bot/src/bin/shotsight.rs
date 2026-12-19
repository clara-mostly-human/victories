//! shotsight: what the other fighter's own shots tell about where it hides, in real games.
//!
//!   shotsight --list FILES.txt --who NAME [--vs NAME*] [--map M] [--frost] [--fire] [--counter] > OUT.jsonl
//!
//! A shot in view carries the tile it was fired from (`origin`, until it bounces). For every tick
//! of fighter X (--who) on which the other is out of sight, one JSON line: how long it has been
//! hidden, where the tracker's ghost stands and how many tiles it holds possible, the other's
//! true tile, and the newest unbounced shot of the other's that X has had in view while it was
//! hidden: its origin, the tick it was first in view, the tick it was really fired.
//! `VICTRIS_SHOT_FIX=1` in the environment turns `Tracker::shot_origin` on, to compare the two.
//! --frost adds a line for each such shot when first seen: whether a frost burst could be aimed
//! at or beside its firing tile, and whether the other stood in that blast 5, 6 and 7 ticks on
//! (it does when left alone; bursts in real play are walked out of).
//! --fire adds a line for a shot at the ghost's tile on every reload while the other hides within
//! 8 tiles (X's real move kept): the hp it deals against the other's real turns.
//! --counter adds a line while a firing tile is fresh (at most 4 ticks old) and X's gun is loaded:
//! standing or stepping to a tile with a line to the firing tile and firing at it, against the
//! other's real turns. The other does not react to these shots in a replay, so the share that
//! lands is far above play (in real games a shot from 3-4 tiles lands about 20%, from 5-8 5%):
//! count the chances by distance and price them with real hit rates.
//! No search is run. Nothing here is a result of a game.

use marshal::tracker::Tracker;
use serde_json::{json, Value};
use victris_engine::events::{visible_events, Event};
use victris_engine::geom::chebyshev;
use victris_engine::observe::View;
use victris_engine::replay::parse_replay;
use victris_engine::turn::RawTurn;
use victris_engine::State;

fn named(want: &Option<String>, name: &str) -> bool {
    match want {
        Some(w) => match w.strip_suffix('*') {
            Some(start) => name.to_lowercase().starts_with(&start.to_lowercase()),
            None => name == w,
        },
        None => true,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let list = opt("--list").expect("--list FILES.txt");
    let who = opt("--who");
    let vs = opt("--vs");
    let map = opt("--map");
    let files: Vec<String> = std::fs::read_to_string(&list).expect("cannot read the list").lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();
    for path in &files {
        let Ok(text) = std::fs::read_to_string(path) else { continue };
        let Ok(r) = parse_replay(&text) else { continue };
        if r.bots.len() < 2 || map.as_ref().map(|m| &r.engine.map.name != m).unwrap_or(false) {
            continue;
        }
        let stem = std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let e = &r.engine;
        let mut s = e.new_match(r.seed);
        let mut states: Vec<State> = vec![s];
        let mut evs: Vec<Vec<Event>> = vec![Vec::new()];
        let mut events: Vec<Event> = Vec::new();
        let mut turns: Vec<[RawTurn; 2]> = Vec::new();
        for t in r.ticks.iter() {
            if s.result.is_some() {
                break;
            }
            e.step_events(&mut s, &t.turns, &mut events);
            turns.push(t.turns);
            states.push(s);
            evs.push(events.clone());
        }
        let n = turns.len();
        for x in (0..2).filter(|&x| named(&who, &r.bots[x]) && named(&vs, &r.bots[1 - x])) {
            let o = 1 - x;
            // the tick each shot of the other's was really fired on: the first state it is in, less one
            let mut born: std::collections::HashMap<u32, i32> = std::collections::HashMap::new();
            for st in states.iter() {
                for p in st.projectiles().iter().filter(|p| p.owner as usize == o) {
                    born.entry(p.id).or_insert(st.tick - 1);
                }
            }
            let mut tracker = Tracker::for_engine(e.clone(), x, r.seed);
            let mut prev: Option<RawTurn> = None;
            let mut hidden = 0i32;
            let mut last_fire = -99i32;
            let mut last_counter = -99i32;
            let mut seen_ids: std::collections::HashSet<u32> = std::collections::HashSet::new();
            // the newest unbounced shot seen while hidden: origin, first tick in view, tick fired
            let mut fix: Option<([i32; 2], i32, i32)> = None;
            for k in 0..n {
                let st = &states[k];
                let view = View::from_state(e, st, x);
                let told: Vec<Value> = visible_events(e, st, x, &evs[k]).iter().map(|ev| ev.to_json(e)).collect();
                tracker.observe(&view, &told, prev);
                prev = Some(turns[k][x]);
                if view.enemy.is_some() || !st.fighters[o].alive {
                    hidden = 0;
                    fix = None;
                    for p in view.projectiles.iter() {
                        seen_ids.insert(p.id);
                    }
                    continue;
                }
                hidden += 1;
                let full = e.rules.attacks.iter().filter_map(|a| match a.kind {
                    victris_engine::rules::AttackKind::Projectile { bounces, .. } => Some(bounces as i32),
                    _ => None,
                }).next().unwrap_or(1);
                let mut new_now = false;
                for p in view.projectiles.iter().filter(|p| p.owner as usize == o + 1) {
                    if seen_ids.insert(p.id) && p.bounces_left == full {
                        let fired = born.get(&p.id).copied().unwrap_or(st.tick - 1);
                        // a shot fired before the other went out of sight says nothing new
                        if st.tick - fired <= hidden {
                            fix = Some((p.origin, st.tick, fired));
                            new_now = true;
                        }
                    }
                }
                if new_now && args.iter().any(|a| a == "--frost") {
                    // a frost burst thrown now at the firing tile, or at a tile beside it that X can aim at
                    let (origin, _, _) = fix.unwrap();
                    let me = st.fighters[x].pos;
                    let (fi, range, radius, fuse) = e.rules.attacks.iter().enumerate().find_map(|(i, a)| match a.kind {
                        victris_engine::rules::AttackKind::Area { range, radius, fuse, .. } => Some((i, range, radius, fuse)),
                        _ => None,
                    }).unwrap();
                    let mut best: Option<[i32; 2]> = None;
                    for dy in -radius..=radius {
                        for dx in -radius..=radius {
                            let t = [origin[0] + dx, origin[1] + dy];
                            if t[0] < 0 || t[1] < 0 || t[0] >= e.map.w || t[1] >= e.map.h || e.map.is_wall(t) || t == me {
                                continue;
                            }
                            if chebyshev(me, t) > range || !victris_engine::observe::can_see(&e.rules, &e.map, me, t) || !e.map.in_blast(t, radius, origin) {
                                continue;
                            }
                            if best.map(|b| chebyshev(t, origin) < chebyshev(b, origin)).unwrap_or(true) {
                                best = Some(t);
                            }
                        }
                    }
                    let at = |lag: usize| best.and_then(|t| states.get(k + lag).map(|s2| e.map.in_blast(t, radius, s2.fighters[o].pos)));
                    let line = json!({
                        "frost": true, "g": stem, "map": e.map.name, "t": st.tick, "d": chebyshev(me, origin), "target": best, "fuse": fuse,
                        "ready": st.fighters[x].cd_attack[fi] == 0, "can_act": st.fighters[x].state == victris_engine::state::FState::Idle,
                        "hit": [at(5), at(6), at(7)], "sb_hp": st.fighters[o].hp,
                    });
                    println!("{line}");
                }
                if args.iter().any(|a| a == "--fire") {
                    // a shot at the ghost's tile on every reload while the other hides within 8 tiles:
                    // X's real turn with that shot added, then X's real turns without attacks, the
                    // other's real turns throughout; the other's hp three ticks on, against the same
                    // without the shot
                    let me = st.fighters[x];
                    let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, victris_engine::rules::AttackKind::Projectile { .. })).unwrap();
                    let ghost = tracker.belief.as_ref().map(|b| b.fighters[o].pos).unwrap_or(st.fighters[o].pos);
                    let none = matches!(turns[k][x].attack, victris_engine::turn::AttackIn::None);
                    if me.state == victris_engine::state::FState::Idle && me.cd_attack[gun] == 0 && none && ghost != me.pos && st.tick - last_fire >= 6
                        && chebyshev(me.pos, st.fighters[o].pos) <= 8 && k + 4 < n
                    {
                        last_fire = st.tick;
                        let run = |first: RawTurn| -> i32 {
                            let mut s2 = *st;
                            let mut ev = Vec::new();
                            for j in 0..4 {
                                if s2.result.is_some() {
                                    break;
                                }
                                let mut both = [RawTurn::IDLE; 2];
                                both[o] = turns[k + j][o];
                                both[x] = if j == 0 { first } else { RawTurn { attack: victris_engine::turn::AttackIn::None, ..turns[k + j][x] } };
                                e.step_events(&mut s2, &both, &mut ev);
                            }
                            s2.fighters[o].hp.max(0)
                        };
                        let with = run(turns[k][x].with_attack(gun as u8, ghost));
                        let without = run(turns[k][x]);
                        let line = json!({"fire": true, "g": stem, "map": e.map.name, "t": st.tick, "hidden": hidden, "dealt": without - with,
                            "ghost_d": chebyshev(ghost, st.fighters[o].pos), "d": chebyshev(me.pos, st.fighters[o].pos), "fixed": fix.map(|f| st.tick - f.2)});
                        println!("{line}");
                    }
                }
                if args.iter().any(|a| a == "--counter") {
                    // the answer to a seen shot: while its firing tile is fresh (fired at most 4 ticks
                    // ago) and our gun is loaded, stand or step to a tile with a line to the firing
                    // tile and fire at it in the same tick. The other's real turns throughout; X idles
                    // after. Against X idling all four ticks from the same position.
                    let me = st.fighters[x];
                    let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, victris_engine::rules::AttackKind::Projectile { .. })).unwrap();
                    if let Some((origin, _, fired)) = fix {
                        if st.tick - fired <= 4 && me.state == victris_engine::state::FState::Idle && me.cd_attack[gun] == 0 && st.tick - last_counter >= 6 && k + 4 < n && origin != me.pos {
                            let run = |first: RawTurn| -> (i32, i32) {
                                let mut s2 = *st;
                                let mut ev = Vec::new();
                                for j in 0..4 {
                                    if s2.result.is_some() {
                                        break;
                                    }
                                    let mut both = [RawTurn::IDLE; 2];
                                    both[o] = turns[k + j][o];
                                    if j == 0 {
                                        both[x] = first;
                                    }
                                    e.step_events(&mut s2, &both, &mut ev);
                                }
                                (s2.fighters[o].hp.max(0), s2.fighters[x].hp.max(0))
                            };
                            let base = run(RawTurn::IDLE);
                            // (tiles to the firing tile after the move, hp dealt, hp it costs us)
                            let mut opts: Vec<(i32, i32, i32)> = Vec::new();
                            let mut moves: Vec<(RawTurn, [i32; 2])> = vec![(RawTurn::IDLE, me.pos)];
                            if me.cd_move == 0 {
                                for dir in 0..8u8 {
                                    let dest = victris_engine::geom::add(me.pos, victris_engine::geom::DIR_VEC[dir as usize]);
                                    if !e.map.step_blocked(me.pos, dir) {
                                        moves.push((RawTurn::step(dir), dest));
                                    }
                                }
                            }
                            for (mv, dest) in moves {
                                if dest != origin && victris_engine::observe::can_see(&e.rules, &e.map, dest, origin) {
                                    let got = run(mv.with_attack(gun as u8, origin));
                                    opts.push((chebyshev(dest, origin), base.0 - got.0, base.1 - got.1));
                                }
                            }
                            if !opts.is_empty() {
                                last_counter = st.tick;
                            }
                            let near = opts.iter().min_by_key(|a| a.0).copied();
                            let best = opts.iter().max_by_key(|a| a.1).copied();
                            let line = json!({"counter": true, "g": stem, "map": e.map.name, "t": st.tick, "age": st.tick - fired, "d": chebyshev(me.pos, origin),
                                "lines": opts.len(), "near": near, "best": best, "can_move": me.cd_move == 0});
                            println!("{line}");
                        }
                    }
                }
                let truth = st.fighters[o].pos;
                let ghost = tracker.belief.as_ref().map(|b| b.fighters[o].pos);
                let line = json!({
                    "g": stem, "map": e.map.name, "t": st.tick, "hidden": hidden, "d": chebyshev(st.fighters[x].pos, truth),
                    "truth": truth, "ghost": ghost, "ghost_d": ghost.map(|g| chebyshev(g, truth)),
                    "possible": tracker.possible.iter().filter(|b| **b).count(),
                    "truth_possible": tracker.possible.get((truth[1] * e.map.w + truth[0]) as usize).copied().unwrap_or(false),
                    "new": new_now,
                    "fix": fix.map(|(p, seen, fired)| json!({"origin": p, "seen": seen, "fired": fired, "d": chebyshev(p, truth)})),
                });
                println!("{line}");
            }
        }
    }
}
