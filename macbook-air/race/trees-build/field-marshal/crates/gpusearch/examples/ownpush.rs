//! By the engine alone: hp after our push against each of the other fighter's turns.   ownpush REPLAY SEAT TICKS
use victris_engine::replay::parse_replay;
use victris_engine::state::Since;
use victris_engine::turn::{AttackIn, DirIn, RawTurn, TargetIn};
use victris_engine::State;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let r = parse_replay(&std::fs::read_to_string(&a[0]).unwrap()).unwrap();
    let (e, me) = (&r.engine, a[1].parse::<usize>().unwrap());
    let ticks: Vec<usize> = a[2].split(',').map(|t| t.parse().unwrap()).collect();
    let mut s = State { since: Since::new(me), ..e.new_match(r.seed) };
    let push = |mv: DirIn, dash: DirIn| RawTurn { mv, dash, attack: AttackIn::Named { attack: 2, target: TargetIn::Missing }, ..RawTurn::IDLE };
    for (k, x) in r.ticks.iter().enumerate() {
        if ticks.contains(&k) {
            println!("tick {k}: we {:?} {} hp, they {:?} {} hp, their cooldowns move {} dash {} {:?}", s.fighters[me].pos, s.fighters[me].hp, s.fighters[1 - me].pos, s.fighters[1 - me].hp, s.fighters[1 - me].cd_move, s.fighters[1 - me].cd_dash, s.fighters[1 - me].cd_attack);
            let mut theirs = vec![("stand".to_string(), RawTurn::IDLE), ("push".into(), push(DirIn::None, DirIn::None))];
            for d in 0..8u8 { let d = DirIn::Dir(d); theirs.push((format!("step {d:?}"), RawTurn { mv: d, ..RawTurn::IDLE })); theirs.push((format!("step {d:?} push"), push(d, DirIn::None))); theirs.push((format!("dash {d:?}"), RawTurn { dash: d, ..RawTurn::IDLE })); }
            for (n, t) in &theirs { let mut z = s; let mut g = [*t, *t]; g[me] = push(DirIn::None, DirIn::None); e.step(&mut z, &g);
                print!("{n}: {}/{}{}  ", z.fighters[me].hp, z.fighters[1 - me].hp, if z.result.is_some() { "!" } else { "" }); }
            println!();
        }
        e.step(&mut s, &x.turns);
    }
}
