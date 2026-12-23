//! hiddenturns: what the solver says of our turns while the opponent is out of sight (`guide::start_round`), in the time of one turn.
//!
//!   hiddenturns POSITIONS.jsonl NETS [--ms 450] [--ticks 5] [--margin 2] [--times 3]
//!
//! A line of POSITIONS: `map`, `x` (our seat), `t`, `state`, `sent`, and `guesses_by_run`: lists of {pos, dash_ready_in,
//! repulsor_ready_in, weight}. For each run: how many ticks all the guesses were solved for and when, how many of our turns stand,
//! and whether the turn sent does. NETS: the folder of the networks the search's lists are made with.
use marshal::guide::{start_round, How};
use marshal::session::turn_json;
use marshal::storeplay::solver::lasting;
use serde_json::Value;
use std::time::{Duration, Instant};
use victris_engine::pvsearch::{Keep, PvConfig, Search};
use victris_engine::{Engine, RawTurn, State};

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut take = |name: &str, or: f64| -> f64 {
        let Some(i) = args.iter().position(|a| a == name) else { return or };
        args.remove(i);
        args.remove(i).parse().expect(name)
    };
    let v0 = std::env::var_os("SHOW").is_some();
    let (ms, ticks, margin, times) = (take("--ms", 450.0), take("--ticks", 5.0) as u32, take("--margin", 2.0), take("--times", 3.0) as u32);
    for l in std::fs::read_to_string(&args[0]).expect("the positions").lines() {
        let v: Value = serde_json::from_str(l).expect("a position");
        let (map, me) = (v["map"].as_str().expect("a map"), v["x"].as_u64().expect("a seat") as usize);
        let e = lasting(&Engine::shipped(map));
        let net = marshal::policy::pv_net(&format!("{}/{map}.json", args[1])).expect("the network");
        let s = marshal::situation::from_json(e, &v["state"]).expect("a state");
        let runs = v["guesses_by_run"].as_array().expect("guesses");
        for (r, run) in runs.iter().enumerate() {
            let at: Vec<(State, f32)> = run
                .as_array()
                .expect("a run")
                .iter()
                .map(|g| {
                    let mut raw = v["state"].clone();
                    let f = &mut raw["fighters"][1 - me];
                    f["pos"] = g["pos"].clone();
                    f["cooldowns"]["dash"] = g["dash_ready_in"].clone();
                    f["cooldowns"]["repulsor"] = g["repulsor_ready_in"].clone();
                    (marshal::situation::from_json(e, &raw).expect("a guess"), g["weight"].as_f64().expect("a weight") as f32)
                })
                .collect();
            assert!(at.iter().all(|a| a.0.fighters[me] == s.fighters[me]));
            let lists: Vec<[Vec<RawTurn>; 2]> = at
                .iter()
                .map(|(s, _)| {
                    let mut search = Search::new(e, net, PvConfig::default());
                    search.iterate(s, 3000);
                    let r = search.root();
                    [0, 1].map(|f| r[f].iter().map(|a| a.0).collect())
                })
                .collect();
            // (a turn as it is sent, but for its tick)
            let bare = |v: &Value| { let mut v = v.clone(); v.as_object_mut().map(|o| o.remove("tick")); v };
            let shown = |t: &RawTurn| bare(&turn_json(0, t, e));
            let sent = lists[0][me].iter().position(|t| shown(t) == bare(&v["sent"]));
            // each guess by itself, without a clock: the worth and what each of our turns gives up at least
            for (i, (s, w)) in at.iter().enumerate().filter(|_| v0) {
                let mut live = marshal::storeplay::solver::Live::new(e, s, me, 60.0, None, false);
                for d in 3..=ticks {
                    let v = live.worth(d).unwrap();
                    let l = &lists[i];
                    let j = live.judge(d, v, [&l[me], &l[1 - me]], margin, [&[]; 2], false, None).unwrap();
                    let low = live.at_least(d, v, &l[me], &[0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0], false).unwrap();
                    // against the worst of the best answers there are, with the time each takes
                    let from = Instant::now();
                    let worst: Vec<f64> = l[me].iter().map(|t| live.gives_up(d, *t, v).unwrap_or(f64::NAN)).collect();
                    println!("     worst, {:.0?} for {}: {}", from.elapsed(), worst.len(), l[me].iter().zip(&worst).map(|(t, c)| format!("{} {c:.1}", shown(t))).collect::<Vec<_>>().join(" "));
                    let rows: Vec<String> = l[me].iter().zip(&low).zip(&j[0].open).map(|((t, c), o)| format!("{}{} {c}", if *o { "" } else { "x" }, shown(t))).collect();
                    println!("   guess {i} at {:?} ({w:.2}), {d} ticks: worth {v:.2}; {}", s.fighters[1 - me].pos, rows.join(" "));
                }
            }
            for _ in 0..times {
                let from = Instant::now();
                let end = from + Duration::from_secs_f64(ms / 1e3);
                let how = How { saver: None, threads: 1, ticks, further: 0, margin, fine: 0.0, alone: 0, alone_on: false, least: 32, line: 0, ahead: false, busy: false, twice: false, own: false, ends: 0.0, among: None, shelf: None, started: from, end };
                let round = start_round(e, &at, me, how);
                round.iter().zip(&lists).for_each(|(b, l)| b.guide.show(l.clone()));
                let mut last = None;
                while Instant::now() < end {
                    for (i, b) in round.iter().enumerate() {
                        if let (0, Some(t)) = (i, b.guide.heard().pop()) {
                            last = Some((t, from.elapsed()));
                        }
                    }
                    std::thread::sleep(Duration::from_micros(200));
                }
                let depths: Vec<_> = round.iter().map(|b| b.said().root.last().map_or(0, |g| g.ticks)).collect();
                match &last {
                    None => println!("tick {} run {r}: nothing said in {ms} ms", v["t"]),
                    Some((t, when)) => {
                        let Keep::Open(open, more) = &t.keep[me] else { panic!() };
                        // (those only the search is to know of are not played)
                        let only = round[0].said().only;
                        let open: Vec<bool> = open.iter().zip(&lists[0][me]).map(|(o, t)| *o && !only.contains(t)).collect();
                        let left: Vec<String> = lists[0][me].iter().zip(&open).filter(|(_, o)| **o).map(|(t, _)| shown(t).to_string()).take(6).collect();
                        println!("tick {} run {r}: solved for {depths:?} ticks, last word after {when:.0?}; {} of {} turns stand (and {} more); the turn sent {}: {:?}; {}", v["t"], open.iter().filter(|o| **o).count(), open.len(), more.len(), v["sent"], sent.map(|i| if open[i] { "stands" } else { "REFUSED" }), left.join(" "));
                    }
                }
            }
        }
    }
}
