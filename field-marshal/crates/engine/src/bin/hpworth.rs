//! What an hp is worth to a network, in its own value (-1 lost to 1 won): the value of recorded positions
//! with some hp taken off the fighter to move for, less the value as they were.
//!
//! hpworth NET LIST DIR HP     LIST and DIR as for `pushes`; every 10th turn of each game
use victris_engine::pvnet::PvNet;
use victris_engine::replay::parse_replay;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let net = PvNet::load(std::path::Path::new(&a[0])).expect("a network");
    let hp: i32 = a[3].parse().unwrap();
    // by the lead in hp before, in steps of 20
    let mut by = std::collections::BTreeMap::<i32, (u32, f64)>::new();
    for l in std::fs::read_to_string(&a[1]).unwrap().lines() {
        let f: Vec<&str> = l.split('\t').collect();
        let us: usize = f[1].parse().unwrap();
        let Ok(r) = std::fs::read_to_string(format!("{}/{}.jsonl", a[2], f[0])).map_err(|e| e.to_string()).and_then(|t| parse_replay(&t)) else { continue };
        let mut s = r.engine.new_match(r.seed);
        for t in &r.ticks {
            if s.result.is_some() {
                break;
            }
            if s.tick % 10 == 5 && s.fighters[us].hp > hp {
                let side = if us == 0 { 1.0 } else { -1.0 };
                let v = net.eval(&r.engine, &s).v0 as f64 * side;
                let mut n = s;
                n.fighters[us].hp -= hp;
                let w = net.eval(&r.engine, &n).v0 as f64 * side;
                let e = by.entry((s.fighters[us].hp - s.fighters[1 - us].hp).div_euclid(20) * 20).or_default();
                e.0 += 1;
                e.1 += v - w;
            }
            r.engine.step(&mut s, &t.turns);
        }
    }
    let (n, d) = by.values().fold((0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
    println!("{hp} hp less: {:.4} an hp over {n} positions", d / n as f64 / hp as f64);
    for (k, (n, d)) in by {
        println!("  ahead by {k} to {}: {n} positions, {:.4} an hp", k + 19, d / n as f64 / hp as f64);
    }
}
