//! netmatch: two networks against each other at the bots' real thinking time, each fighter seeing only its own view.
//!
//!   netmatch MAP A B OUT FIRST PAIRS MS
//!
//! A, B: `own:DIR` or `live:DIR`, DIR holding the network as MAP.json. `own`: the search decides every tick, over its guesses when
//! the other is out of sight (what networks taught blind are made for, `ownplay`'s side); `live`: hand rules before the first sight and
//! after 10 ticks out of sight, as the live bots play. Both on the GPU search of the live bots (`tree_pv_flow`), one after the other,
//! each with the chip to itself for MS a move. Starts FIRST, FIRST+1, ..., each twice with the seats swapped; a line a game is added
//! to OUT, and starts that have both lines there are skipped. A file `hold` beside OUT pauses before the next game, `stop` ends.

use marshal::policy::{decide, Playbook, LAST_ROOT, PV_ORACLE, PV_TRUTH};
use marshal::tracker::{Sync, Tracker};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Write;
use std::time::{Duration, Instant};
use victris_engine::events::{visible_events, Event};
use victris_engine::map::PadKind;
use victris_engine::observe::{can_see, View};
use victris_engine::{turn::RawTurn, Engine};

fn book(side: &str, ms: u64, seat: usize) -> Playbook {
    let (kind, dir) = side.split_once(':').expect("own:DIR or live:DIR");
    let mut v = json!({
        "tree_ms": ms, "tree_value": 1.0, "tree_gen": 13, "tree_dash_burst": true, "tree_depth_buff": 24, "tree_quiet_buff": 10,
        "tree_threads": 1, "tree_reuse": true, "tree_slam_prior": 0.228, "tree_pv_dir": dir, "tree_pv_weigh": 0.0,
        "tree_pv_nodes": 150_000, "tree_pv_lead": 256, "tree_pv_fog_ticks": 10, "tree_pv_fog_maps": ["columns-21", "pillars-21"],
        "tree_pv_corner_shots": true, "tree_pv_wall_shots": true, "tree_pv_corner_maps": ["columns-21", "pillars-21"],
        "tree_pv_gpu_dir": dir, "tree_pv_flight": 1024, "tree_pv_flight_loss": 0.0, "tree_pv_gpu_nodes": 300_000, "tree_pv_gpu_threads": 1,
        "tree_pv_flight_batch": 256, "tree_pv_flight_out": 2, "tree_pv_flight_pairs": true,
        "tree_pv_flow": true, "tree_pv_flow_out": 2, "tree_pv_flow_side": false, "tree_pv_flow_nodes": 1_200_000, "tree_pv_flow_least": 0.0,
        "tree_pv_flow_waiting": 2048, "tree_pv_flow_ahead": 0, "tree_pv_flow_known": 524_288, "tree_pv_flow_together": 8, "tree_pv_flow_heavy": 128,
        "tree_pv_flow_armed": 12,
    });
    match kind {
        "own" => {
            let more = json!({"tree_pv_unseen_lead": true, "tree_pv_open": true, "tree_pv_carry": true, "tree_pv_fog_ticks": 100_000,
                "tree_pv_fog_maps": ["columns-21", "pillars-21", "arena-21"], "tree_pv_wander": 1e-6, "tree_pv_wander_seed": seat + 1});
            more.as_object().unwrap().iter().for_each(|(k, x)| { v[k] = x.clone(); });
        }
        "live" => {}
        _ => panic!("own:DIR or live:DIR"),
    }
    let mut b = Playbook::from_json(kind, &v);
    b.name = kind.into();
    b
}

/// decisions of one kind: how many, new lines, ms, and the longest
#[derive(Default, Clone, Copy)]
struct Kind(u32, f64, f64, f64);

fn play(e: &Engine, seed: i64, books: [&Playbook; 2]) -> (i32, [i32; 2], i32, String) {
    PV_ORACLE.with(|o| *o.borrow_mut() = None);
    PV_TRUTH.with(|o| *o.borrow_mut() = None);
    let mut s = e.new_match(seed);
    let mut trackers = [0, 1].map(|i| Tracker::for_engine(e.clone(), i, seed));
    [0, 1].iter().for_each(|i| trackers[*i].unseen_deeds = books[*i].name == "own");
    let (mut prev, mut events): ([Option<RawTurn>; 2], Vec<Event>) = ([None; 2], Vec::new());
    let mut kinds: [BTreeMap<&'static str, Kind>; 2] = Default::default();
    let (mut lost, mut ticks_seen, mut refused) = (0, 0, [0u32; 2]);
    // by fighter: ticks on its tile now and the longest such stay, pads taken (power, health), hp lost to the zone
    let (mut stay, mut still, mut took, mut zone) = ([0u32; 2], [0u32; 2], [[0u32; 2]; 2], [0i32; 2]);
    while s.result.is_none() {
        let mut turns = [RawTurn::IDLE; 2];
        for i in 0..2 {
            // all this fighter is told
            let view = View::from_state(e, &s, i);
            let told: Vec<Value> = visible_events(e, &s, i, &events).iter().map(|v| v.to_json(e)).collect();
            let t = &mut trackers[i];
            if t.observe(&view, &told, prev[i]) == Sync::Mismatch {
                lost += 1;
                eprintln!("start {seed} tick {} fighter {i} mismatch: {}", s.tick, t.last_mismatch.clone().unwrap_or_default());
            }
            LAST_ROOT.with(|l| *l.borrow_mut() = None);
            let begun = Instant::now();
            let d = decide(t, &view, books[i]);
            let ms = begun.elapsed().as_secs_f64() * 1e3;
            let new = LAST_ROOT.with(|l| l.borrow().as_ref().map_or(0, |r| if view.enemy.is_some() { r.sims } else { d.sims }));
            let k = kinds[i].entry(d.note).or_default();
            *k = Kind(k.0 + 1, k.1 + new as f64, k.2 + ms, k.3.max(ms));
            turns[i] = d.turn;
            prev[i] = Some(d.turn);
        }
        ticks_seen += can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) as u32;
        let at = [0, 1].map(|i| s.fighters[i].pos);
        e.step_events(&mut s, &turns, &mut events);
        for v in &events {
            match v {
                Event::Rejected { fighter, .. } => refused[*fighter as usize - 1] += 1,
                Event::Pickup { fighter, kind, .. } => took[(*kind != PadKind::Power) as usize][*fighter as usize - 1] += 1,
                Event::ZoneDamage { fighter, damage } => zone[*fighter as usize - 1] += damage,
                _ => {}
            }
        }
        for i in 0..2 {
            stay[i] = if s.fighters[i].pos == at[i] { stay[i] + 1 } else { 0 };
            still[i] = still[i].max(stay[i]);
        }
    }
    let z = victris_engine::pvsearch::outcome(&s).unwrap() as i32;
    let said = [0, 1].map(|i| kinds[i].iter().map(|(n, k)| format!("{}:{}x{:.0}k,{:.0}ms,{:.0}", n.replace(' ', "-"), k.0, k.1 / k.0 as f64 / 1e3, k.2 / k.0 as f64, k.3)).collect::<Vec<_>>().join(" "));
    let end = format!("ticks {} seen {ticks_seen} mismatch {lost} refused {},{} end {} still {},{} power {},{} health {},{} zone {},{} | first {} | second {}", s.tick, refused[0], refused[1], s.result.unwrap().reason.name(), still[0], still[1], took[0][0], took[0][1], took[1][0], took[1][1], zone[0], zone[1], said[0], said[1]);
    (z, [0, 1].map(|i| s.fighters[i].damage_dealt as i32), s.tick, end)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (map, out) = (&a[0], std::path::PathBuf::from(&a[3]));
    let (first, pairs, ms): (i64, i64, u64) = (a[4].parse().unwrap(), a[5].parse().unwrap(), a[6].parse().unwrap());
    let e = Engine::shipped(map);
    // (a tree for each fighter that plays with a folder: two folders need one each, which halves the memory)
    let trees = if a[1].split_once(':').unwrap().1 == a[2].split_once(':').unwrap().1 { 2 } else { 1 };
    marshal::gpuflow::STORES.store(trees, std::sync::atomic::Ordering::Relaxed);
    for side in [&a[1], &a[2]] {
        let b = book(side, ms, 0);
        marshal::gpu::wait(&b.tree_pv_gpu_dir);
        assert!(marshal::gpuflow::wait(&b.tree_pv_gpu_dir, b.flow_ways()) > 0, "no store for {side}");
    }
    let beside = |n: &str| out.parent().unwrap().join(n).exists();
    for seed in first..first + pairs {
        for seat in 0..2 {
            let had = std::fs::read_to_string(&out).unwrap_or_default();
            if had.lines().any(|l| l.starts_with(&format!("GAME {seed} {seat} "))) {
                continue;
            }
            while beside("hold") && !beside("stop") {
                std::thread::sleep(Duration::from_secs(2));
            }
            if beside("stop") {
                return;
            }
            let (x, y, begun) = (book(&a[1], ms, seat), book(&a[2], ms, 1 - seat), Instant::now());
            let (z, dealt, _, said) = play(&e, seed, if seat == 0 { [&x, &y] } else { [&y, &x] });
            // (for A: 1 won, 0.5 drawn, 0 lost; hp dealt less hp taken)
            let sign = if seat == 0 { 1 } else { -1 };
            let line = format!("GAME {seed} {seat} {} {:+} {said} | {:.0} s\n", (1 + sign * z) as f64 / 2.0, sign * (dealt[0] - dealt[1]), begun.elapsed().as_secs_f64());
            std::fs::OpenOptions::new().create(true).append(true).open(&out).unwrap().write_all(line.as_bytes()).unwrap();
            print!("{line}");
        }
    }
}
