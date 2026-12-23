//! routes PACK [--map M] [--ticks N] [--ours G,P,F] [--theirs G,P,F] [--power T,T]: works the movement map back from
//! the packed setups and says how much of the map leads to one.

use std::time::Instant;
use victris_engine::movemap::MoveMap;
use victris_engine::routes::{Arms, Table};
use victris_engine::setuppack::Pack;
use victris_engine::Engine;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |n: &str| args.iter().position(|a| a == n).map(|i| args[i + 1].clone());
    let list = |n: &str, or: &str| opt(n).unwrap_or(or.into()).split(',').map(|x| x.parse::<i32>().unwrap()).collect::<Vec<_>>();
    let e = Engine::shipped(&opt("--map").unwrap_or("columns-21".into()));
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[0]).unwrap()).unwrap();
    let m = MoveMap::new(&e, |_| true);
    if let Some(list) = opt("--probe") {
        // sizes of the look ahead in real turns
        let ticks: usize = opt("--ticks").map_or(8, |n| n.parse().unwrap());
        for l in std::fs::read_to_string(list).unwrap().lines().take(12) {
            let r = victris_engine::replay::parse_replay(&std::fs::read_to_string(l).unwrap()).unwrap();
            let mut s = r.engine.new_match(r.seed);
            for t in &r.ticks[..r.ticks.len().min(90)] {
                e.step(&mut s, &t.turns);
            }
            let t = Instant::now();
            println!("{:?} {:.0} ms", victris_engine::routes::probe(&m, &pack, &e, &s, ticks), t.elapsed().as_secs_f64() * 1e3);
        }
        return;
    }
    let three = |v: Vec<i32>| [v[0] as u8, v[1] as u8, v[2] as u8];
    let power = list("--power", "0,0");
    let arms = Arms { waits: [three(list("--ours", "0,0,0")), three(list("--theirs", "0,0,0"))], power: [power[0], power[1]] };
    let than = [0.5, 2.0, 4.0, 8.0, 12.0];
    let t = Instant::now();
    let on = Table::on(&m, &pack, &arms);
    let say = |k: usize, a: &Table, b: &Table, t: Instant| {
        let (far, share, mean) = a.compare(b, &than);
        println!("{k:>3} ticks back: worth over {than:?} hp in {} %, mean {mean:.2} hp, changed by {far:.2} at most, {:.1} s", share.iter().map(|x| format!("{:.1}", x * 100.0)).collect::<Vec<_>>().join(" "), t.elapsed().as_secs_f64());
    };
    say(0, &on, &on, t);
    let mut now = on.back(&m, &on);
    for k in 1..=list("--ticks", "6")[0] as usize {
        let t = Instant::now();
        let next = now.back(&m, &on);
        say(k + 1, &next, &now, t);
        now = next;
    }
}
