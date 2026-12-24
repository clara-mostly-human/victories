//! solver MAP OUT_DIR: `vulnerable` for every tile of a map, a file each for both dashes ready, ours alone, theirs alone, neither.
//! solver REPLAY TICK SEAT MOVE OUT_FILE: `aims` for a turn of a replay.
//! solver PACK REPLAY TICKS SEAT OUT_DIR [WEAPON]: `count` for turns of a replay (TICKS: 107,108), a file each, and `exposed` once in positions-MAP.json.
//! With WEAPON as if SEAT used it in that turn: setups-TICK-without-WEAPON.json.
use victris_engine::movemap::facts::Facts;
use victris_engine::replay::parse_replay;
use victris_engine::setuppack::Pack;
use victris_engine::Engine;
use victris_solver::{aims, count, crossing, exposed, vulnerable};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if let [map, dir] = &a[..] {
        let e = Engine::shipped(map);
        let (facts, pack) = (Facts::of_feet(&e), Pack::new(&e, "").0);
        let c = crossing(&e, &facts, &pack);
        for (name, dash) in [("both", [true, true]), ("ours", [true, false]), ("theirs", [false, true]), ("neither", [false, false])] {
            let all = vulnerable(&c, &e, dash);
            let json: Vec<_> = all.iter().map(|s| serde_json::json!({ "tile": s.tile, "sees": s.sees, "hidden": s.hidden, "slam": s.slam, "caught": s.caught, "cornered": s.cornered })).collect();
            let pads: Vec<_> = e.map.pads.iter().map(|p| (p.pos, format!("{:?}", p.kind))).collect();
            std::fs::write(format!("{dir}/vulnerable-{map}-dash-{name}.json"), serde_json::json!({ "size": [e.map.w, e.map.h], "pads": pads, "spots": json }).to_string()).unwrap();
        }
        return;
    }
    // (five words either way: this one's second is a single tick)
    if let Ok(t0) = a[1].parse::<usize>() {
        let r = parse_replay(&std::fs::read_to_string(&a[0]).unwrap()).unwrap();
        let (e, x) = (&r.engine, a[2].parse::<usize>().unwrap());
        let (facts, pack) = (Facts::of_feet(e), Pack::new(e, "").0);
        let mut s = e.new_match(r.seed);
        r.ticks[..t0].iter().for_each(|t| { e.step(&mut s, &t.turns); });
        let all = aims(&crossing(e, &facts, &pack), e, &s, x, a[3].parse().unwrap());
        let json: Vec<_> = all.iter().map(|k| serde_json::json!({ "weapon": e.rules.attacks[k.weapon].name, "at": k.at, "hits": k.hits })).collect();
        let waits: Vec<_> = e.rules.attacks.iter().zip(s.fighters[x].cd_attack).map(|(a, w)| (&a.name, w)).collect();
        std::fs::write(&a[4], serde_json::json!({ "waits": waits, "aims": json }).to_string()).unwrap();
        return;
    }
    let ([pack, replay, ticks, seat, dir] | [pack, replay, ticks, seat, dir, _]) = &a[..] else { panic!("solver PACK REPLAY TICKS SEAT OUT_DIR [WEAPON]") };
    let used = a.get(5);
    let clock = std::time::Instant::now();
    let r = parse_replay(&std::fs::read_to_string(replay).unwrap()).unwrap();
    let e = &r.engine;
    let pack = Pack::from_bytes(e, &std::fs::read(pack).unwrap()).unwrap();
    println!("setups read: {:.1} s", clock.elapsed().as_secs_f64());
    let facts = Facts::of_feet(e);
    let c = crossing(e, &facts, &pack);
    println!("map ready: {:.1} s", clock.elapsed().as_secs_f64());
    let file = format!("{dir}/positions-{}.json", e.map.name);
    let table: Vec<f32> = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(|| {
        let t = exposed(&c, e);
        std::fs::write(&file, serde_json::json!(t).to_string()).unwrap();
        t
    });
    println!("positions ready: {:.1} s", clock.elapsed().as_secs_f64());
    for t0 in ticks.split(',').map(|t| t.parse::<usize>().unwrap()) {
        let mut s = e.new_match(r.seed);
        r.ticks[..t0].iter().for_each(|t| { e.step(&mut s, &t.turns); });
        let x: usize = seat.parse().unwrap();
        if let Some(name) = used {
            let k = e.rules.attacks.iter().position(|a| a.name == *name).unwrap();
            s.fighters[x].cd_attack[k] = e.rules.attacks[k].cooldown;
        }
        let all = count(&c, e, &s, x, &table);
        let json: Vec<_> = all.iter().map(|k| serde_json::json!({ "go": k.go, "by": k.setups.map(|b| b.to_vec()), "after": k.after })).collect();
        std::fs::write(format!("{dir}/setups-{t0}{}.json", used.map_or(String::new(), |w| format!("-without-{w}"))), serde_json::json!(json).to_string()).unwrap();
        println!("tick {t0}: {:.1} s", clock.elapsed().as_secs_f64());
    }
}
