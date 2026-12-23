//! sbbench: a playbook's decisions on chosen ticks of real games, one JSON line each.
//!
//!   sbbench --list FILES.txt --who NAME [--vs NAME*] [--map M] --book A.json [--book B.json ...] --out OUT.jsonl
//!           [--from T --to T] [--hidden D] [--pads B,A] [--all] [--at TICKS.tsv] [--iters N] [--threads T] [--limit N]
//!
//! FILES.txt names ladder replays (plain .jsonl), one a line. In each game of fighter X (--who)
//! the chosen ticks are decided again by each playbook from the real position, through the same
//! tracker and `decide` as the live bot; the tracker is always fed the real game (as in foresee).
//! Ticks are chosen by: --from/--to (a tick range), --hidden D (X does not see the other and the
//! other is within D tiles), --pads B,A (B ticks before a power pad appears to A after), --all,
//! --at TICKS.tsv (game, seat, tick a line: these, for the fighter in that seat, whoever it is).
//!
//! Each line: the game (file stem), map, tick, playbook, what decided (`note`), both positions and hp,
//! whether X sees the other, the turn the playbook sent and the turn X really sent, and what each
//! leads to against the other's REAL turns: after one tick, and after a second tick in which X
//! stands still and the other plays its real next turn (so a shot in flight lands): hp of both,
//! tiles from X to the nearest power pad. Also what the other really did that tick and, when the
//! learned search decided, its value, the share of its lines on the other's real turn, and our turns
//! at the root with their lines and worths.
//! Nothing here is a result of a game.

use marshal::policy::{decide, pv_forget, pv_ponder, Playbook, LAST_ROOT};
use marshal::tracker::Tracker;
use serde_json::{json, Value};
use std::io::Write;
use victris_engine::events::{visible_events, Event};
use victris_engine::geom::chebyshev;
use victris_engine::map::PadKind;
use victris_engine::observe::View;
use victris_engine::replay::parse_replay;
use victris_engine::rules::AttackKind;
use victris_engine::state::NO_BUFF;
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

fn phys(mut s: State) -> State {
    for f in s.fighters.iter_mut() {
        f.cd_shout = 0;
    }
    s
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let list = opt("--list").expect("--list FILES.txt");
    let who = opt("--who");
    let vs = opt("--vs");
    let map = opt("--map");
    let from: i32 = opt("--from").and_then(|s| s.parse().ok()).unwrap_or(i32::MAX);
    let to: i32 = opt("--to").and_then(|s| s.parse().ok()).unwrap_or(i32::MIN);
    let hidden: Option<i32> = opt("--hidden").and_then(|s| s.parse().ok());
    let pads: Option<(usize, usize)> = opt("--pads").and_then(|s| {
        let mut it = s.split(',').filter_map(|v| v.parse::<usize>().ok());
        Some((it.next()?, it.next()?))
    });
    let all = args.iter().any(|a| a == "--all");
    let at: Option<std::collections::HashSet<(String, usize, usize)>> = opt("--at").map(|p| {
        let row = |l: &str| {
            let f: Vec<&str> = l.split('\t').collect();
            Some((f.first()?.to_string(), f.get(1)?.parse().ok()?, f.get(2)?.parse().ok()?))
        };
        std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p}: {e}")).lines().filter_map(row).collect()
    });
    let limit: usize = opt("--limit").and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
    let threads: usize = opt("--threads").and_then(|s| s.parse().ok()).unwrap_or(1);
    let iters: Option<u64> = opt("--iters").and_then(|s| s.parse().ok());
    let out = std::sync::Mutex::new(std::io::BufWriter::new(std::fs::File::create(opt("--out").expect("--out OUT.jsonl")).expect("cannot write --out")));
    let mut books: Vec<(String, Playbook)> = Vec::new();
    for (i, a) in args.iter().enumerate() {
        if a == "--book" {
            let path = args[i + 1].clone();
            let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap_or_else(|e| panic!("{path}: {e}"));
            if let Some(d) = v.get("default").cloned() {
                v = d;
            }
            if let Some(n) = iters {
                v["tree_iters"] = Value::from(n);
            }
            let name = std::path::Path::new(&path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or(path.clone());
            books.push((name.clone(), Playbook::from_json(&name, &v)));
        }
    }
    let files: Vec<String> = std::fs::read_to_string(&list).expect("cannot read the list").lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let taken = std::sync::atomic::AtomicUsize::new(0);
    let lines = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| loop {
                let j = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(path) = files.get(j) else { break };
                if taken.load(std::sync::atomic::Ordering::Relaxed) >= limit {
                    break;
                }
                let Ok(text) = std::fs::read_to_string(path) else { continue };
                let Ok(r) = parse_replay(&text) else { continue };
                if r.bots.len() < 2 || map.as_ref().map(|m| &r.engine.map.name != m).unwrap_or(false) {
                    continue;
                }
                let stem = std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                let asked = |x: usize| at.as_ref().is_none_or(|a| a.iter().any(|t| t.0 == stem && t.1 == x));
                let xs: Vec<usize> = (0..2).filter(|&x| named(&who, &r.bots[x]) && named(&vs, &r.bots[1 - x]) && asked(x)).collect();
                if xs.is_empty() {
                    continue;
                }
                taken.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let winner = r.result.as_ref().and_then(|w| w.winner);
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
                if n < 3 {
                    continue;
                }
                let index = |want: u8| {
                    e.rules.attacks.iter().position(|k| match (&k.kind, want) {
                        (AttackKind::Projectile { .. }, 0) => true,
                        (AttackKind::Area { .. }, 1) => true,
                        (AttackKind::Burst { .. }, 2) => true,
                        _ => false,
                    })
                };
                let (shot, frost, burst) = (index(0), index(1), index(2));
                let power_pads: Vec<(usize, [i32; 2])> = e.map.pads.iter().enumerate().filter(|(_, d)| d.kind == PadKind::Power).map(|(i, d)| (i, d.pos)).collect();
                let mut local: Vec<String> = Vec::new();
                for &x in &xs {
                    let o = 1 - x;
                    let appears: Vec<usize> = (1..n).filter(|&k| evs[k].iter().any(|ev| matches!(ev, Event::PickupSpawn { kind: PadKind::Power, .. }))).collect();
                    let mut marked = vec![all; n];
                    for k in 0..n {
                        if at.as_ref().is_some_and(|a| a.contains(&(stem.clone(), x, k))) {
                            marked[k] = true;
                        }
                        let st = &states[k];
                        if st.tick >= from && st.tick <= to {
                            marked[k] = true;
                        }
                        if let Some(d) = hidden {
                            let view = View::from_state(e, st, x);
                            if view.enemy.is_none() && st.fighters[o].alive && chebyshev(st.fighters[x].pos, st.fighters[o].pos) <= d {
                                marked[k] = true;
                            }
                        }
                    }
                    if let Some((b, a)) = pads {
                        for &p in &appears {
                            for k in p.saturating_sub(b)..=(p + a).min(n - 1) {
                                marked[k] = true;
                            }
                        }
                    }
                    let warm = |k: usize| (k..(k + 3).min(n)).any(|q| marked[q]);
                    let two = |st: &State, mine: RawTurn, k: usize| -> (State, State, bool) {
                        let mut s1 = *st;
                        let mut both = [RawTurn::IDLE; 2];
                        both[x] = mine;
                        both[o] = turns[k][o];
                        let mut ev = Vec::new();
                        e.step_events(&mut s1, &both, &mut ev);
                        let knocked = ev.iter().any(|v| matches!(v, Event::Knockback { target, .. } if *target as usize == x + 1));
                        let mut s2 = s1;
                        if k + 1 < n && s2.result.is_none() {
                            let mut both = [RawTurn::IDLE; 2];
                            both[o] = turns[k + 1][o];
                            e.step_events(&mut s2, &both, &mut ev);
                        }
                        (s1, s2, knocked)
                    };
                    let near = |st: &State, at: &State| power_pads.iter().filter(|(i, _)| st.pads[*i].available || st.pads[*i].respawn_tick - st.tick <= 30).map(|(_, p)| chebyshev(*p, at.fighters[x].pos)).min().unwrap_or(-1);
                    for (name, book) in books.iter() {
                        pv_forget();
                        let mut tracker = Tracker::for_engine(e.clone(), x, r.seed);
                        let mut prev: Option<RawTurn> = None;
                        for k in 0..n {
                            let st = &states[k];
                            let view = View::from_state(e, st, x);
                            let told: Vec<Value> = visible_events(e, st, x, &evs[k]).iter().map(|ev| ev.to_json(e)).collect();
                            tracker.observe(&view, &told, prev);
                            // a tick not decided here still counts for what the bot keeps (the last sighting)
                            marshal::policy::watch(&tracker, &view, book);
                            prev = Some(turns[k][x]);
                            if !warm(k) {
                                continue;
                            }
                            LAST_ROOT.with(|l| *l.borrow_mut() = None);
                            let d = decide(&tracker, &view, book);
                            if book.tree_pv_ponder > 0 && (d.note == "pv" || d.note.starts_with("pv-gpu")) {
                                pv_ponder(&tracker, book, book.tree_pv_ponder, None);
                            }
                            if !marked[k] {
                                continue;
                            }
                            let root = LAST_ROOT.with(|l| l.borrow().as_ref().filter(|r| r.root.tick == st.tick).map(|r| (if x == 0 { r.value } else { -r.value }, r.acts[o].clone(), r.acts[x].clone())));
                            let real_next = &states[k + 1];
                            let (b1, b2, bk) = two(st, d.turn, k);
                            let (r1, r2, rk) = two(st, turns[k][x], k);
                            let (fo, fo2) = (st.fighters[o], real_next.fighters[o]);
                            let fired = |i: Option<usize>| i.map(|i| fo.cd_attack[i] == 0 && fo2.cd_attack[i] > 0).unwrap_or(false);
                            let okind = if fired(burst) {
                                "repulsor"
                            } else if fired(frost) {
                                "frost"
                            } else if fired(shot) {
                                "shot"
                            } else if fo.cd_dash == 0 && fo2.cd_dash > 0 {
                                "dash"
                            } else if fo2.pos != fo.pos {
                                "step"
                            } else {
                                "stay"
                            };
                            let mut share: Option<f64> = None;
                            let mut listed = false;
                            let mut value: Option<f64> = None;
                            if let (Some((v, theirs, _)), true) = (root.as_ref(), d.note == "pv") {
                                value = Some(*v);
                                let all_lines: u32 = theirs.iter().map(|t| t.1).sum();
                                let want = phys(*real_next);
                                let mut on = 0u32;
                                for t in theirs.iter() {
                                    let mut s1 = *st;
                                    let mut both = [RawTurn::IDLE; 2];
                                    both[x] = turns[k][x];
                                    both[o] = t.0;
                                    let mut ev = Vec::new();
                                    e.step_events(&mut s1, &both, &mut ev);
                                    if phys(s1) == want {
                                        on += t.1;
                                        listed = true;
                                    }
                                }
                                share = Some(on as f64 / all_lines.max(1) as f64);
                            }
                            // our turns at the root: each with its lines and what they were worth
                            let mine: Vec<Value> = root.iter().flat_map(|r| r.2.iter()).filter(|t| t.1 > 0).map(|t| json!([marshal::session::turn_json(st.tick, &t.0, e), t.1, (t.2 * 1000.0).round() / 1000.0])).collect();
                            let me = st.fighters[x];
                            let pw = |f: &victris_engine::state::Fighter| if f.power_until != NO_BUFF { (f.power_until - st.tick).max(0) } else { 0 };
                            let line = json!({
                                "g": stem, "map": e.map.name, "x": x, "won": winner == Some(x as i64 + 1), "t": st.tick, "book": name, "note": d.note, "sims": d.sims,
                                "xp": me.pos, "op": fo.pos, "xhp": me.hp, "ohp": fo.hp, "xpow": pw(&me), "opow": pw(&fo), "sees": view.enemy.is_some(),
                                "xcd": [me.cd_move, me.cd_dash, shot.map(|i| me.cd_attack[i]).unwrap_or(0), frost.map(|i| me.cd_attack[i]).unwrap_or(0), burst.map(|i| me.cd_attack[i]).unwrap_or(0)],
                                "sent": marshal::session::turn_json(st.tick, &d.turn, e), "real": marshal::session::turn_json(st.tick, &turns[k][x], e),
                                "same": phys(b1) == phys(*real_next),
                                "oreal": marshal::session::turn_json(st.tick, &turns[k][o], e), "okind": okind, "share": share, "mine": mine, "listed": listed, "value": value,
                                "b1": [b1.fighters[x].hp, b1.fighters[o].hp], "r1": [r1.fighters[x].hp, r1.fighters[o].hp],
                                "b2": [b2.fighters[x].hp, b2.fighters[o].hp], "r2": [r2.fighters[x].hp, r2.fighters[o].hp],
                                "bpos": b1.fighters[x].pos, "rpos": r1.fighters[x].pos, "bk": bk, "rk": rk,
                                "pad0": near(st, st), "bpad": near(st, &b1), "rpad": near(st, &r1),
                                "pads": power_pads.iter().map(|(i, _)| if st.pads[*i].available { 0 } else { (st.pads[*i].respawn_tick - st.tick).max(1) }).collect::<Vec<i32>>(),
                            });
                            local.push(line.to_string());
                        }
                    }
                }
                lines.fetch_add(local.len(), std::sync::atomic::Ordering::Relaxed);
                let mut w = out.lock().unwrap();
                for l in &local {
                    let _ = writeln!(w, "{l}");
                }
                let _ = w.flush();
            });
        }
    });
    eprintln!("sbbench: {} games, {} lines", taken.load(std::sync::atomic::Ordering::Relaxed), lines.load(std::sync::atomic::Ordering::Relaxed));
}
