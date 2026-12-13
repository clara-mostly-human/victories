//! shotsight: what the other fighter's own shots tell about where it hides, in real games.
//!
//!   shotsight --list FILES.txt --who NAME [--vs NAME*] [--map M] [--frost] > OUT.jsonl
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
