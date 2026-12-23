//! playon: real games played on from chosen turns, by one playbook against another.
//!
//!   playon --at TICKS.tsv --games DIR --book A.json [--book B.json ...] --other O.json --iters N [--ticks 30]
//!          [--again R] [--differ] [--threads T] > OUT
//!
//! TICKS.tsv has a turn a line: game, seat, tick. Each game is replayed up to that turn, both fighters'
//! trackers fed what each saw. From there the fighter in that seat plays with every --book in turn, the
//! other with --other, for --ticks turns or to the end. --again R does it R times, each with one line more a
//! move than the last (the search has no luck in it, so the same number of lines gives the same game).
//! With --differ a turn is only played on when the books do not all begin with the same move.
//! One line each: game, seat, tick, book, which time, hp ahead before and after 1, 2, 3... turns, the turns
//! our fighter sent, what took hp ([turns after the start, 1 if it was ours, what, hp]), and the result if
//! the game ended (1 won, 0 drawn, -1 lost).

use marshal::policy::{decide, pv_forget, watch, Playbook};
use marshal::session::turn_json;
use marshal::tracker::Tracker;
use serde_json::{json, Value};
use victris_engine::events::{visible_events, Event};
use victris_engine::observe::View;
use victris_engine::replay::{parse_replay, Replay};
use victris_engine::state::State;
use victris_engine::turn::RawTurn;

fn book(path: &str, iters: u64) -> (String, Playbook) {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut v = v.get("default").cloned().unwrap_or(v);
    v["tree_iters"] = Value::from(iters);
    let name = std::path::Path::new(path).file_stem().unwrap().to_string_lossy().to_string();
    let b = Playbook::from_json(&name, &v);
    (name, b)
}

struct Line {
    /// our hp lead before the turn and after every turn from it on
    lead: Vec<i32>,
    sent: Vec<Value>,
    hits: Vec<Value>,
    result: Option<i32>,
}

/// The game from turn `at` on.
fn play(r: &Replay, x: usize, at: usize, ours: &Playbook, theirs: &Playbook, ticks: usize) -> Line {
    let e = &r.engine;
    pv_forget();
    let mut s: State = e.new_match(r.seed);
    let mut trackers = [0, 1].map(|i| Tracker::for_engine(e.clone(), i, r.seed));
    let mut prev: [Option<RawTurn>; 2] = [None; 2];
    let mut events: Vec<Event> = Vec::new();
    let (mut lead, mut sent, mut hits) = (Vec::new(), Vec::new(), Vec::new());
    for k in 0..at + ticks {
        if s.result.is_some() {
            break;
        }
        let mut both = if k < at { r.ticks[k].turns } else { [RawTurn::IDLE; 2] };
        for i in 0..2 {
            let view = View::from_state(e, &s, i);
            let told: Vec<Value> = visible_events(e, &s, i, &events).iter().map(|ev| ev.to_json(e)).collect();
            trackers[i].observe(&view, &told, prev[i]);
            let pb = if i == x { ours } else { theirs };
            watch(&trackers[i], &view, pb);
            // (three real turns before it are decided too, so the search goes in with a tree as it would)
            if k + 3 >= at {
                let d = decide(&trackers[i], &view, pb);
                if k >= at {
                    both[i] = d.turn;
                }
            }
            prev[i] = Some(both[i]);
        }
        if k >= at {
            if k == at {
                lead.push(s.fighters[x].hp - s.fighters[1 - x].hp);
            }
            sent.push(turn_json(s.tick, &both[x], e));
        }
        e.step_events(&mut s, &both, &mut events);
        if k >= at {
            for ev in &events {
                let (who, what, hp) = match ev {
                    Event::Hit { target, attack, damage, .. } => (*target, e.rules.attacks[*attack as usize].name.as_str(), *damage),
                    Event::WallSlam { target, damage, .. } => (*target, "wall", *damage),
                    Event::ZoneDamage { fighter, damage } => (*fighter, "zone", *damage),
                    Event::Pickup { fighter, kind, .. } => (*fighter, kind.name(), 0),
                    _ => continue,
                };
                hits.push(json!([k + 1 - at, (who as usize == x + 1) as u8, what, hp]));
            }
            lead.push(s.fighters[x].hp - s.fighters[1 - x].hp);
        }
    }
    let result = s.result.as_ref().map(|w| w.winner.map_or(0, |w| if w as usize == x + 1 { 1 } else { -1 }));
    Line { lead, sent, hits, result }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let number = |name: &str, or: usize| opt(name).map_or(or, |s| s.parse().unwrap_or_else(|_| panic!("{name} {s}")));
    let (iters, ticks, again) = (number("--iters", 800) as u64, number("--ticks", 30), number("--again", 1));
    let differ = args.iter().any(|a| a == "--differ");
    let dir = opt("--games").expect("--games DIR");
    let paths: Vec<&String> = args.iter().enumerate().filter(|(i, _)| *i > 0 && args[i - 1] == "--book").map(|(_, a)| a).collect();
    let other = opt("--other").expect("--other O.json");
    let at = std::fs::read_to_string(opt("--at").expect("--at TICKS.tsv")).expect("cannot read --at");
    let rows: Vec<(String, usize, usize)> = at
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Some((f.first()?.to_string(), f.get(1)?.parse().ok()?, f.get(2)?.parse().ok()?))
        })
        .collect();
    // every round of all the turns before the next one, so a run that is stopped has whole rounds
    let jobs: Vec<(usize, usize)> = (0..again).flat_map(|a| (0..rows.len()).map(move |i| (a, i))).collect();
    let rounds: Vec<(Vec<(String, Playbook)>, Playbook)> = (0..again as u64).map(|a| (paths.iter().map(|p| book(p, iters + a)).collect(), book(&other, iters + a).1)).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..number("--threads", 4) {
            sc.spawn(|| loop {
                let Some((a, i)) = jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { return };
                let (id, x, tick) = &rows[*i];
                let Some(r) = std::fs::read_to_string(format!("{dir}/{id}.jsonl")).ok().and_then(|t| parse_replay(&t).ok()).filter(|r| *tick < r.ticks.len()) else { continue };
                let (books, other) = &rounds[*a];
                if differ {
                    let first: Vec<Value> = books.iter().flat_map(|(_, b)| play(&r, *x, *tick, b, other, 1).sent).collect();
                    if first.windows(2).all(|w| w[0] == w[1]) {
                        continue;
                    }
                }
                for (name, b) in books {
                    let Line { lead, sent, hits, result } = play(&r, *x, *tick, b, other, ticks);
                    println!("{}", json!({ "g": id, "x": x, "t": tick, "book": name, "again": a, "lead": lead, "sent": sent, "hits": hits, "result": result }));
                }
            });
        }
    });
}
