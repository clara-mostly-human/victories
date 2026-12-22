//! storeaudit: why a bot that plays the exact short answer lost, from the arena's replays.
//!
//!   storeaudit --list REPLAYS.txt [--who A] [--depth 3] [--threads 4] [--deep K] [--every N] [--budget 30]
//!
//! For every game it plays the replay again on the exact engine, with the bot's own tracker
//! watching, and writes JSON lines:
//! - "move": a tick the bot answered from a solve (opponent in sight, within --dist): the position
//!   it believed in is solved afresh, and the turn it really sent is compared: its odds in the
//!   fresh mix, and what it gives up over the depth (0 = as good as the best). Also the worth of
//!   the true position over 1..=depth ticks (every --every ticks to --deep) and how the hp lead
//!   really went over as many ticks.
//!   (--back K: also what the position was worth over the last 1..=K ticks up to the hit)
//! - "takeover" (--takeover A.json --other B.json): the last ticks before each loss played again.
//! - "range" (--range 3,4,5): for each tick it lost hp and K ticks up to the end of that tick: the
//!   change of the hp lead as it was, the floor (the solver's worth K ticks before: what it could
//!   count on whatever the other did) and the ceiling (the best it could have had with the other's
//!   turns known), all over the same K ticks.
//! - "each" (--each T1,T2,.. --depth D): at those ticks the position as it was, and what every move
//!   without an attack, and the turn really sent, gives up over D ticks.
//! - "net" (--net DIR): the one-tick game with the network at its end against the search.
//! - "loss": each time it lost hp: the cause, the ticks since the other sent it (frost thrown, shot
//!   fired), and the notice: with the other's turns as they were, the fewest ticks before the end
//!   of the tick of the hit from which some way of moving escapes it without another loss.

use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use marshal::storeplay::solver::{look, Live};
use marshal::tracker::Tracker;
use victris_engine::events::{visible_events, Event};
use victris_engine::observe::View;
use victris_engine::replay::parse_replay;
use victris_engine::rules::AttackKind;
use victris_engine::turn::{DirIn, RawTurn};
use victris_engine::{Engine, FState, State};

fn lead(s: &State, x: usize) -> i32 {
    s.fighters[x].hp.max(0) - s.fighters[1 - x].hp.max(0)
}

fn dist(s: &State) -> i32 {
    let (a, b) = (s.fighters[0].pos, s.fighters[1].pos);
    (a[0] - b[0]).abs().max((a[1] - b[1]).abs())
}

/// The fewest ticks, counting the tick of the hit, from which fighter `x` could have got through
/// the tick `t` with at least `less` hp more than it had (and lost no more anywhere on the way),
/// had the other sent the turns it did. None: not even from `most` ticks before.
fn notice(e: &Engine, states: &[State], turns: &[[RawTurn; 2]], t: usize, x: usize, less: i32, most: usize) -> Option<usize> {
    let mut moves = vec![RawTurn::IDLE];
    moves.extend((0..8u8).map(RawTurn::step));
    moves.extend((0..8u8).map(|d| RawTurn { dash: DirIn::Dir(d), ..RawTurn::IDLE }));
    let want = states[t + 1].fighters[x].hp.max(0) + less;
    for k in 1..=most.min(t + 1) {
        let from = t + 1 - k;
        let mut now = vec![states[from]];
        for q in from..=t {
            let mut next = Vec::new();
            let mut seen = HashSet::new();
            for s in &now {
                for m in &moves {
                    let f = &s.fighters[x];
                    if *m != RawTurn::IDLE && (f.state != FState::Idle || (m.dash == DirIn::None && f.cd_move > 0) || (m.dash != DirIn::None && f.cd_dash > 0)) {
                        continue;
                    }
                    let mut st = *s;
                    let mut pair = turns[q];
                    pair[x] = *m;
                    e.step(&mut st, &pair);
                    let (a, b) = (&st.fighters[x], &st.fighters[1 - x]);
                    if !a.alive || a.hp < want {
                        continue;
                    }
                    if seen.insert((a.pos, a.hp, a.cd_move, a.cd_dash, a.state_end, b.pos, b.hp, st.n_projectiles)) {
                        next.push(st);
                    }
                }
            }
            now = next;
            if now.is_empty() {
                break;
            }
        }
        if !now.is_empty() {
            return Some(k);
        }
    }
    None
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |n: &str| args.iter().position(|a| a == n).and_then(|i| args.get(i + 1)).cloned();
    let num = |n: &str, d: f64| opt(n).and_then(|v| v.parse().ok()).unwrap_or(d);
    let who = opt("--who").unwrap_or_else(|| "A".into());
    let (depth, deep, every) = (num("--depth", 3.0) as u32, num("--deep", 0.0) as u32, num("--every", 1.0).max(1.0) as i32);
    let (near, budget) = (num("--dist", 6.0) as i32, num("--budget", 30.0));
    let back_to = num("--back", 0.0) as u32;
    // --back-from K: not the shorter ones; --pick N: every Nth tick with a loss only
    let (back_from, pick, q_hits) = (num("--back-from", 1.0) as usize, num("--pick", 1.0).max(1.0) as usize, std::sync::atomic::AtomicUsize::new(0));
    let book = |n: &str, name: &str| opt(n).map(|p| marshal::policy::Playbook::from_json(name, &serde_json::from_str(&std::fs::read_to_string(p).expect("playbook")).expect("playbook")));
    let takeover = book("--takeover", "A").zip(book("--other", "B"));
    let ks: Vec<usize> = opt("--ks").unwrap_or_else(|| "3,5,7,10,14".into()).split(',').filter_map(|v| v.parse().ok()).collect();
    let range: Vec<usize> = opt("--range").unwrap_or_default().split(',').filter_map(|v| v.parse().ok()).collect();
    let each: Vec<usize> = opt("--each").unwrap_or_default().split(',').filter_map(|v| v.parse().ok()).collect();
    let no_floor = num("--floor", 1.0) == 0.0;
    let mirror = num("--mirror", 0.0) > 0.0;
    let losses = num("--losses", 1.0) > 0.0;
    let checks = num("--checks", 1.0) > 0.0;
    let files: Vec<String> = std::fs::read_to_string(opt("--list").expect("--list REPLAYS.txt")).expect("list").lines().filter(|l| !l.trim().is_empty()).map(str::to_string).collect();
    let lines = num("--lines", 3200.0) as u32;
    let nets: Option<HashMap<String, victris_engine::pvnet::PvNet>> = opt("--net").map(|d| {
        victris_engine::shipped::MAP_NAMES.iter().filter_map(|m| Some((m.to_string(), victris_engine::pvnet::PvNet::load(std::path::Path::new(&format!("{d}/{m}.json")))?))).collect()
    });
    let stored = opt("--store").map(|p| marshal::store::Store::open(std::path::Path::new(&p)).expect("--store"));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out = std::sync::Mutex::new(std::io::stdout());
    let say = |v: serde_json::Value| {
        let mut o = out.lock().unwrap();
        let _ = writeln!(o, "{v}");
        let _ = o.flush();
    };
    std::thread::scope(|scope| {
        for _ in 0..num("--threads", 1.0) as usize {
            scope.spawn(|| loop {
                let Some(path) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { break };
                let Ok(r) = std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|t| parse_replay(&t)) else { continue };
                let Some(x) = r.bots.iter().position(|b| *b == who) else { continue };
                let e = &r.engine;
                let game = std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                // the game again, with every state, and what the bot believed at each
                let mut s = e.new_match(r.seed);
                let mut tracker = Tracker::for_engine(e.clone(), x, r.seed);
                let (mut states, mut turns, mut said, mut believed, mut seen) = (vec![s], Vec::new(), Vec::<Vec<Event>>::new(), Vec::new(), Vec::new());
                let mut events: Vec<Event> = Vec::new();
                for t in &r.ticks {
                    if s.result.is_some() {
                        break;
                    }
                    let view = View::from_state(e, &s, x);
                    let told: Vec<serde_json::Value> = visible_events(e, &s, x, &events).iter().map(|v| v.to_json(e)).collect();
                    tracker.observe(&view, &told, turns.last().map(|t: &[RawTurn; 2]| t[x]));
                    believed.push(tracker.belief);
                    seen.push(view.enemy.is_some());
                    e.step_events(&mut s, &t.turns, &mut events);
                    turns.push(t.turns);
                    states.push(s);
                    said.push(events.clone());
                }
                let n = turns.len();
                for t in 0..n {
                    let s = &states[t];
                    if !checks || !seen[t] || dist(s) > near || s.fighters[x].state != FState::Idle || !s.fighters[x].alive {
                        continue;
                    }
                    let Some(b) = believed[t] else { continue };
                    let mut row = json!({ "what": "move", "g": game, "t": t, "dist": dist(s) });
                    if depth > 0 {
                        row["same_print"] = json!(look(e, &b, x, depth).0 == look(e, s, x, depth).0);
                        let mut l = Live::new(e, &b, x, budget, None, false);
                        if let Some(g) = l.solve(depth).filter(|g| g.depth == depth) {
                            let sent = turns[t][x];
                            row["odds"] = json!(g.mix.iter().find(|m| m.0 == sent).map(|m| m.1).unwrap_or(0.0));
                            row["mix"] = json!(g.mix.iter().map(|m| m.1).collect::<Vec<_>>());
                            row["gives_up"] = json!(l.gives_up(depth, sent, g.worth));
                            // the same turn read for the wrong seat: what a mix-up would look like
                            let mut w = Live::new(e, &b, 1 - x, budget, None, false);
                            row["other_worth"] = json!(w.solve(depth).filter(|h| h.depth == depth).map(|h| h.worth));
                            row["believed_worth"] = json!(g.worth);
                        }
                    }
                    // --mirror 1: the answer goes into a store and the position's images under the
                    // map's own symmetries are asked for: the store must have them, and the turns
                    // read back must be as good there as the best (solved afresh)
                    if mirror && s.tick % every == 0 {
                        let mut l = Live::new(e, s, x, budget, None, true);
                        if let Some(g) = l.solve(depth).filter(|g| g.depth == depth) {
                            let shelf: HashMap<u128, marshal::store::Answer> = l.kept().into_iter().collect();
                            let sym = victris_engine::pvnet::Sym::of(e);
                            for k in 1..4 {
                                if !sym.ok[k] {
                                    continue;
                                }
                                let im = sym.state(k, s);
                                let (key, pic, _) = look(e, &im, x, depth);
                                let Some(a) = shelf.get(&key) else {
                                    say(json!({ "what": "image", "g": game, "t": t, "image": k, "found": false }));
                                    continue;
                                };
                                let mix = a.mix(im.fighters[x].pos, pic);
                                let mut f = Live::new(e, &im, x, budget, None, false);
                                let fresh = f.solve(depth).filter(|g| g.depth == depth);
                                let lost: Vec<Option<f64>> = mix.iter().map(|m| fresh.as_ref().and_then(|h| f.gives_up(depth, m.0, h.worth))).collect();
                                say(json!({ "what": "image", "g": game, "t": t, "image": k, "found": true, "picture": pic.0, "worth": [g.worth, a.worth, fresh.as_ref().map(|h| h.worth)], "gives_up": lost }));
                            }
                        }
                    }
                    // --store PATH: where the store has the believed position, the turn sent against
                    // the stored answer: is it one of its turns, and what does it give up
                    if let Some(st) = &stored {
                        let hit = (1..=depth.max(3)).rev().find_map(|d| {
                            let (k, sym, _) = look(e, &b, x, d);
                            st.get(k).map(|a| (d, sym, a))
                        });
                        if let Some((d, sym, a)) = hit {
                            let mut l = Live::new(e, &b, x, budget, None, false);
                            let fresh = l.solve(d).filter(|g| g.depth == d);
                            row["stored"] = json!({ "depth": d, "sym": sym.0, "worth": a.worth, "sent_in_it": a.mix(b.fighters[x].pos, sym).iter().any(|m| m.0 == turns[t][x]),
                                "fresh_worth": fresh.as_ref().map(|g| g.worth), "gives_up": fresh.as_ref().and_then(|g| l.gives_up(d, turns[t][x], g.worth)) });
                        }
                    }
                    if deep + depth > 0 && s.tick % every == 0 {
                        let mut l = Live::new(e, s, x, budget, None, false);
                        let most = deep.max(depth);
                        let mut worths = Vec::new();
                        // one tick deeper at a time, each kept as it finishes
                        for d in 1..=most {
                            match l.solve(d).filter(|g| g.depth == d && !l.stopped()) {
                                Some(g) => worths.push(g.worth),
                                None => break,
                            }
                        }
                        row["worths"] = json!(worths);
                        row["went"] = json!((1..=most as usize).map(|d| lead(&states[(t + d).min(n)], x) - lead(s, x)).collect::<Vec<_>>());
                        row["clear"] = json!((1..=most as usize).map(|d| (t..(t + d).min(n)).all(|q| seen[q])).collect::<Vec<_>>());
                    }
                    say(row);
                }
                // --net DIR [--lines N]: "net-end" against the search on the same positions: what the
                // network makes of the position for this fighter, the one-tick game's worth, the
                // search's value, and what the search thinks of the turn the one-tick game sends
                if let Some(net) = &nets {
                    let Some(net) = net.get(&e.map.name) else { continue };
                    let sign = if x == 0 { 1.0 } else { -1.0 };
                    let won = match r.result.as_ref().and_then(|w| w.winner) { None => 0, Some(w) if w == x as i64 + 1 => 1, _ => -1 };
                    for t in 0..n {
                        let s = &states[t];
                        if s.tick % every != 0 || !seen[t] || dist(s) > near || s.fighters[x].state != FState::Idle || !s.fighters[x].alive {
                            continue;
                        }
                        let (worth, mix) = marshal::storeplay::solver::net_end(e, net, s, x);
                        let mut search = victris_engine::pvsearch::Search::new(e, net, victris_engine::pvsearch::PvConfig { lead_at: 256, max_nodes: 150_000, ..Default::default() });
                        search.iterate(s, lines);
                        let root = &search.root()[x];
                        let all: u32 = root.iter().map(|a| a.1).sum();
                        let Some(top) = root.iter().max_by_key(|a| a.1) else { continue };
                        let share = |m: &RawTurn| root.iter().find(|a| a.0 == *m).map(|a| a.1 as f64 / all.max(1) as f64);
                        let q = |m: &RawTurn| root.iter().find(|a| a.0 == *m && a.1 > 0).map(|a| a.2 as f64);
                        let head = mix.iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
                        // for scale: the turns the search picks from 1 and from 32 lines, by the same judge
                        let small = |k: u32| {
                            let mut one = victris_engine::pvsearch::Search::new(e, net, victris_engine::pvsearch::PvConfig { lead_at: 256, max_nodes: 150_000, ..Default::default() });
                            one.iterate(s, k);
                            one.root()[x].iter().max_by_key(|a| a.1).map(|a| a.0).and_then(|t| q(&t))
                        };
                        say(json!({ "what": "net", "real": marshal::session::turn_json(s.tick, &turns[t][x], e), "believed_sent": marshal::storeplay::solver::net_end(e, net, &believed[t].unwrap_or(*s), x).1.iter().map(|m| marshal::session::turn_json(s.tick, &m.0, e)).collect::<Vec<_>>(), "real_odds": marshal::storeplay::solver::net_end(e, net, &believed[t].unwrap_or(*s), x).1.iter().find(|m| m.0 == turns[t][x]).map(|m| m.1), "q32": small(32), "q4": small(4), "g": game, "t": t, "won": won, "lead": lead(s, x), "net": net.eval(e, s).v0 as f64 * sign, "one_tick": worth, "search": search.value() as f64 * sign, "turns": mix.len(),
                            "sent_listed": share(&head.0).is_some(), "sent_share": share(&head.0), "sent_q": q(&head.0), "top_share": share(&top.0), "top_q": top.2, "same": head.0 == top.0,
                            "sent": marshal::session::turn_json(s.tick, &head.0, e), "top": marshal::session::turn_json(s.tick, &top.0, e), "n_turns": root.len() }));
                    }
                }
                if !losses {
                    continue;
                }
                if !each.is_empty() {
                    for t in each.iter().copied().filter(|t| *t < n) {
                        let s = &states[t];
                        let mut l = Live::new(e, s, x, budget, None, false);
                        let g = l.solve(depth).filter(|g| g.depth == depth);
                        let mut moves = vec![RawTurn::IDLE];
                        moves.extend((0..8u8).map(RawTurn::step));
                        moves.extend((0..8u8).map(|d| RawTurn { dash: DirIn::Dir(d), ..RawTurn::IDLE }));
                        moves.push(turns[t][x]);
                        let give: Vec<_> = g.iter().flat_map(|g| moves.iter().map(|m| (marshal::session::turn_json(s.tick, m, e), l.gives_up(depth, *m, g.worth))).collect::<Vec<_>>()).collect();
                        let who = |i: usize| { let f = &s.fighters[i]; json!({ "at": f.pos, "hp": f.hp, "step": f.cd_move, "dash": f.cd_dash, "attacks": f.cd_attack, "state": format!("{:?}", f.state), "free": f.state_end, "power": f.power_until }) };
                        say(json!({ "what": "each", "t": t, "depth": depth, "worth": g.as_ref().map(|g| g.worth), "us": who(x), "them": who(1 - x), "zone": s.zone_radius, "tick": s.tick, "seen": seen[t], "frost": s.areas().iter().map(|b| json!([b.owner, b.pos, b.radius, b.explodes_tick])).collect::<Vec<_>>(), "shots": s.projectiles().iter().map(|p| format!("{p:?}")).collect::<Vec<_>>(), "gives_up": give }));
                    }
                    continue;
                }
                if !range.is_empty() {
                    let hits: Vec<usize> = (0..n).filter(|t| states[t + 1].fighters[x].hp.max(0) < states[*t].fighters[x].hp.max(0)).collect();
                    for t in hits {
                        if q_hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % pick != 0 {
                            continue;
                        }
                        for k in range.iter().filter(|k| **k <= t + 1) {
                            let from = t + 1 - k;
                            let (s, after) = (&states[from], &states[t + 1]);
                            let at = std::time::Instant::now();
                            let theirs: Vec<RawTurn> = turns[from..=t].iter().map(|p| p[1 - x]).collect();
                            let ceiling = marshal::storeplay::solver::best_known(e, s, x, &theirs);
                            let took = at.elapsed().as_secs_f64();
                            let floor = if no_floor { None } else { Live::new(e, s, x, budget, None, false).solve(*k as u32).filter(|g| g.depth == *k as u32).map(|g| g.worth) };
                            let lost = |i: usize| s.fighters[i].hp.max(0) - after.fighters[i].hp.max(0);
                            say(json!({ "what": "range", "g": game, "t": t, "k": k, "hit": states[t].fighters[x].hp.max(0) - after.fighters[x].hp.max(0), "lost": lost(x), "dealt": lost(1 - x), "real": lead(after, x) - lead(s, x),
                                "floor": floor, "ceiling": ceiling, "secs": [took, at.elapsed().as_secs_f64() - took] }));
                        }
                    }
                    continue;
                }
                // --takeover A.json --other B.json [--ks 3,5,7,10,14]: for each tick it lost hp, the game
                // from K ticks before the end of that tick again, with playbook A in its place and B in
                // the other's: how the hp lead then went to the end of that tick, against how it went
                if let Some((a, b)) = &takeover {
                    let hits: Vec<usize> = (0..n).filter(|t| states[t + 1].fighters[x].hp.max(0) < states[*t].fighters[x].hp.max(0)).collect();
                    for t in hits {
                        if q_hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % pick != 0 {
                            continue;
                        }
                        for k in &ks {
                            if *k > t {
                                continue;
                            }
                            let from = t + 1 - k;
                            let mut s = states[from];
                            // the trackers after tick `from - 1`'s observation
                            let mut tr = [0, 1].map(|i| {
                                let mut tr = Tracker::for_engine(e.clone(), i, r.seed);
                                for q in 0..from {
                                    let view = View::from_state(e, &states[q], i);
                                    let before = if q == 0 { Vec::new() } else { said[q - 1].clone() };
                                    let told: Vec<serde_json::Value> = visible_events(e, &states[q], i, &before).iter().map(|v| v.to_json(e)).collect();
                                    tr.observe(&view, &told, if q == 0 { None } else { Some(turns[q - 1][i]) });
                                }
                                tr
                            });
                            let mut events = if from == 0 { Vec::new() } else { said[from - 1].clone() };
                            let mut last = [0, 1].map(|i| if from == 0 { None } else { Some(turns[from - 1][i]) });
                            for _ in from..=t {
                                if s.result.is_some() {
                                    break;
                                }
                                let mut pair = [RawTurn::IDLE; 2];
                                for i in 0..2 {
                                    let view = View::from_state(e, &s, i);
                                    let told: Vec<serde_json::Value> = visible_events(e, &s, i, &events).iter().map(|v| v.to_json(e)).collect();
                                    tr[i].observe(&view, &told, last[i]);
                                    pair[i] = marshal::policy::decide(&tr[i], &view, if i == x { a } else { b }).turn;
                                    last[i] = Some(pair[i]);
                                }
                                e.step_events(&mut s, &pair, &mut events);
                            }
                            let hp = |s: &State, i: usize| s.fighters[i].hp.max(0);
                            let (f, g) = (&states[from], &states[t + 1]);
                            say(json!({ "what": "takeover", "g": game, "t": t, "k": k, "lost": hp(f, x) - hp(g, x), "dealt": hp(f, 1 - x) - hp(g, 1 - x), "lost_then": hp(f, x) - hp(&s, x), "dealt_then": hp(f, 1 - x) - hp(&s, 1 - x) }));
                        }
                    }
                    continue;
                }
                let me = x as u8 + 1;
                // when the other sent what is in the air: shots by id, frost by id
                let (mut shot, mut frost): (HashMap<u32, usize>, HashMap<u32, usize>) = Default::default();
                for t in 0..n {
                    let mut landed = None;
                    let mut ended = Vec::new();
                    for v in &said[t] {
                        match v {
                            Event::ProjectileSpawn { projectile, owner, .. } if *owner != me => {
                                shot.insert(*projectile, t);
                            }
                            Event::AreaSpawn { area, owner, .. } if *owner != me => {
                                frost.insert(*area, t);
                            }
                            Event::AreaExplode { area, owner, .. } if *owner != me => landed = frost.get(area).copied(),
                            Event::ProjectileEnd { projectile, .. } => ended.extend(shot.get(projectile).copied()),
                            _ => {}
                        }
                    }
                    let mut hurt: Vec<(&str, i32, Option<usize>)> = Vec::new();
                    for v in &said[t] {
                        match v {
                            Event::Hit { target, attack, damage, .. } if *target == me => match e.rules.attacks[*attack as usize].kind {
                                AttackKind::Projectile { .. } => hurt.push(("shot", *damage, ended.iter().max().copied())),
                                AttackKind::Area { .. } => hurt.push(("frost", *damage, landed)),
                                AttackKind::Burst { .. } => hurt.push(("repulsor", *damage, Some(t))),
                            },
                            Event::WallSlam { target, damage, .. } if *target == me => hurt.push(("wall slam", *damage, Some(t))),
                            Event::Collision { damage, .. } => hurt.push(("collision", *damage, Some(t))),
                            Event::ZoneDamage { fighter, damage } if *fighter == me => hurt.push(("zone", *damage, None)),
                            Event::Pickup { fighter, kind, .. } if *fighter != me => {
                                let got = states[t + 1].fighters[1 - x].hp - states[t].fighters[1 - x].hp;
                                say(json!({ "what": "pad", "g": game, "t": t, "kind": kind.name(), "hp": got }));
                            }
                            _ => {}
                        }
                    }
                    let real: i32 = states[t].fighters[x].hp.max(0) - states[t + 1].fighters[x].hp.max(0);
                    // --back K: what the position was worth 1, 2, ... K ticks before the end of this
                    // tick, over just those ticks: near 0 = until then nothing was lost yet
                    let mut back = Vec::new();
                    if !hurt.is_empty() {
                        if q_hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % pick != 0 {
                            continue;
                        }
                        for k in back_from..=(back_to as usize).min(t + 1) {
                            let mut l = Live::new(e, &states[t + 1 - k], x, budget, None, false);
                            match l.solve(k as u32).filter(|g| g.depth == k as u32 && !l.stopped()) {
                                Some(g) => back.push(g.worth),
                                None => break,
                            }
                        }
                    }
                    for (cause, damage, sent) in hurt {
                        let k = notice(e, &states, &turns, t, x, damage.min(real.max(1)), 16);
                        say(json!({ "what": "loss", "g": game, "t": t, "cause": cause, "damage": damage, "real": real, "sent": sent.map(|q| t - q), "notice": k, "back": back, "back_from": back_from, "seen": seen[t], "seen_sent": sent.map(|q| seen[q]), "powered": states[t].fighters[1 - x].power_until > t as i32 }));
                    }
                }
                say(json!({ "what": "game", "g": game, "ticks": n, "hp": [states[n].fighters[x].hp.max(0), states[n].fighters[1 - x].hp.max(0)], "won": r.result.as_ref().and_then(|w| w.winner) == Some(me as i64) }));
            });
        }
    });
}
