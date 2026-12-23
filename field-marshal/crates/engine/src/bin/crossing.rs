//! crossing PACK HABITS STILL --work-out: works out `Still` for columns and writes it to STILL.
//! crossing PACK HABITS OUT --targets DIR GAME:TICK:SEAT: the setups hot at each tick from a real turn on, as targets (see
//! searcher/crossing/FORM.md in the shared folder).
//! crossing PACK HABITS STILL DIR GAME:TICK:SEAT.. [--ticks N]: what the searcher finds on real turns, for both sides.

use std::time::Instant;
use victris_engine::crossing::{Crossing, Found};
use victris_engine::movemap::facts::Facts;
use victris_engine::replay::parse_replay;
use victris_engine::searcher::go_name;
use victris_engine::setuppack::Pack;
use victris_engine::stayout::go_of;
use victris_engine::Engine;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let ticks: usize = args.iter().position(|a| a == "--ticks").map_or(24, |i| args[i + 1].parse().unwrap());
    let e = Engine::shipped("columns-21");
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[0]).unwrap()).unwrap();
    let habits: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let w: Vec<f32> = serde_json::from_value(habits["weights"]["map, after"].clone()).unwrap();
    let facts = Facts::of(&e);
    let t = Instant::now();
    let mut c = Crossing::new(&e, facts, &pack, w);
    println!("{} setups, ready in {:.1} s", pack.len(), t.elapsed().as_secs_f64());
    if args[3] == "--work-out" {
        // (a table there already is what it begins with)
        if let Ok(b) = std::fs::read(&args[2]) {
            c.read_still(&b).unwrap();
        }
        let (before, mut all) = (std::mem::take(&mut c.still), Vec::new());
        for power in [[false, false], [true, false], [false, true], [true, true]] {
            let t = Instant::now();
            let (s, k) = c.work_out(power, before.get(power[0] as usize + 2 * power[1] as usize), 0.02, 120);
            println!("power {power:?}: {k} ticks back, {:.0} s", t.elapsed().as_secs_f64());
            all.push(s);
        }
        c.still = all;
        std::fs::write(&args[2], c.still_bytes()).unwrap();
        return;
    }
    if args[3] == "--targets" {
        let f: Vec<&str> = args[5].split(':').collect();
        let (tick, x): (usize, usize) = (f[1].parse().unwrap(), f[2].parse().unwrap());
        let r = parse_replay(&std::fs::read_to_string(format!("{}/{}.jsonl", args[4], f[0])).unwrap()).unwrap();
        let mut s = r.engine.new_match(r.seed);
        r.ticks[..tick].iter().for_each(|t| {
            e.step(&mut s, &t.turns);
        });
        let by = [0, 1].map(|k| {
            let i = if k == 0 { x } else { 1 - x };
            let ticks: Vec<_> = (0..=14).map(|t| {
                let all = c.targets(&e, &s, i, t);
                let some = if t % 5 == 0 { all.clone() } else { Vec::new() };
                serde_json::json!({ "tick": t, "targets": all.len(), "sum of hp": all.iter().map(|x| x.4 as f64).sum::<f64>(), "all": some })
            }).collect();
            let (w, power) = victris_engine::setupbook::waits(&s, i, &victris_engine::setupbook::weapons(&e));
            serde_json::json!({ "seeker": i, "waits (blocked, step, dash, gun, push, frost)": w, "power-up lasts": power, "at": s.fighters[i].pos, "ticks": ticks })
        });
        std::fs::write(&args[2], serde_json::json!({ "game": f[0], "tick": tick, "tiles": "x + 21 * y", "waits": facts.m.waits.iter().map(|w| [w.held, w.step, w.dash]).collect::<Vec<_>>(), "seekers": by }).to_string()).unwrap();
        return;
    }
    c.read_still(&std::fs::read(&args[2]).unwrap()).unwrap();
    for ask in args[4..].iter().filter(|a| a.contains(':')) {
        let f: Vec<&str> = ask.split(':').collect();
        let (tick, x): (usize, usize) = (f[1].parse().unwrap(), f[2].parse().unwrap());
        let r = parse_replay(&std::fs::read_to_string(format!("{}/{}.jsonl", args[3], f[0])).unwrap()).unwrap();
        let mut s = r.engine.new_match(r.seed);
        r.ticks[..tick].iter().for_each(|t| {
            e.step(&mut s, &t.turns);
        });
        println!("\n{} tick {tick}", f[0]);
        for (i, who) in [(x, "we"), (1 - x, "they")] {
            let p = &s.fighters[i];
            println!("  {who}: {} hp at {:?}, step in {}, dash in {}, attacks in {:?}, power until {}", p.hp, p.pos, p.cd_move, p.cd_dash, p.cd_attack, p.power_until);
        }
        for (i, who) in [(x, "WE into setups"), (1 - x, "THEY into setups on us")] {
            let t = Instant::now();
            let Some(l) = c.look(&e, &s, i, false) else {
                println!("  {who}: stunned or slowed");
                continue;
            };
            println!("  {who}: {} ticks with the real waits, {:.0} ms; played: {}", l.deep(), t.elapsed().as_secs_f64() * 1e3, go_name(go_of(&r.ticks[tick].turns[i])));
            let mut found: Vec<Found> = (0..17).filter(|g| victris_engine::habits::may(&e, &s, i, *g)).map(|g| c.follow(&l, g, ticks)).collect();
            found.sort_by(|a, b| (b.odds * b.hp).total_cmp(&(a.odds * a.hp)));
            for f in &found {
                let best: Vec<String> = f.ends.iter().take(2).map(|(k, t, p, at)| format!("{:.0}%: {:.0} hp in {t} ticks, {:?} v {:?}", 100.0 * p, k.map_or(0.0, |k| pack.at(k as usize).net), facts.m.tile(at[0]), facts.m.tile(at[1]))).collect();
                println!("    {:<12} a setup in {:4.1}%, after {:4.1} ticks, {:4.1} hp ({})", go_name(f.go), 100.0 * f.odds, f.ticks, f.hp, best.join("; "));
            }
        }
    }
}
