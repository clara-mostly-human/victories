//! answers PACK HABITS SURE LIST: what they get after each of our moves, once with both sides mixing (what `tactics` counts) and
//! once with them answering that one move as well as they can. LIST: group, replay, tick, our seat, the move played.

use victris_engine::crossing::Crossing;
use victris_engine::habits::may;
use victris_engine::movemap::{facts::Facts, GOS};
use victris_engine::replay::parse_replay;
use victris_engine::searcher::go_name;
use victris_engine::setuppack::Pack;
use victris_engine::stayout::go_of;
use victris_engine::Engine;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped("columns-21");
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[0]).unwrap()).unwrap();
    let habits: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let mut c = Crossing::new(&e, Facts::of(&e), &pack, serde_json::from_value(habits["weights"]["map, after"].clone()).unwrap());
    c.read_sure(&std::fs::read(&args[2]).unwrap()).unwrap();
    c.real = 6;
    println!("group\tgame\ttick\tmoves\tplayed\tmixed\tanswered\tleast\tsafest\treal\ton_before\ton_net\ton_gain\tslowed\tpower");
    for line in std::fs::read_to_string(&args[3]).unwrap().lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let (tick, us): (i32, usize) = (f[2].parse().unwrap(), f[3].parse().unwrap());
        let r = parse_replay(&std::fs::read_to_string(f[1]).unwrap()).unwrap();
        let mut s = r.engine.new_match(r.seed);
        let mut turns = r.ticks.iter().map(|t| t.turns);
        while s.tick < tick && s.result.is_none() {
            e.step(&mut s, &turns.next().unwrap());
        }
        // what really came of it
        let (mut n, real) = (s, turns.next().unwrap());
        e.step(&mut n, &real);
        let on = |s: &_| pack.on(s, 1 - us).map_or((0.0, 0.0), |o| (pack.win(o).net, pack.win(o).gain));
        let Some(l) = c.look(&e, &s, 1 - us, true) else { continue };
        let mixed = c.both(&l)[1];
        let answered = |go: usize| (0..GOS).filter(|g| may(&e, &s, 1 - us, *g)).map(|g| c.after(&l, g, go)).fold(0.0f32, f32::max);
        let ours: Vec<usize> = (0..GOS).filter(|g| may(&e, &s, us, *g)).collect();
        let Some(played) = ours.iter().copied().find(|g| go_name(*g) == f[4]) else { continue };
        let (least, safest) = ours.iter().map(|g| (answered(*g), *g)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        println!("{}\t{}\t{tick}\t{}\t{}\t{:.2}\t{:.2}\t{least:.2}\t{}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{}\t{}", f[0], f[1].rsplit('/').next().unwrap(), ours.len(), f[4], mixed[played], answered(played), go_name(safest), c.after(&l, go_of(&real[1 - us]), go_of(&real[us])), on(&s).0, on(&n).0, on(&n).1, n.fighters[us].cd_move, (n.fighters[1 - us].power_until >= n.tick) as i32);
    }
}
