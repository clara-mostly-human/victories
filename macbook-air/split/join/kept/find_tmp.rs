//! not for keeping: looks for made-up positions with what tests/hidden.rs needs
use marshal::storeplay::solver::{lasting, Live};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{shares, PvConfig};
use victris_engine::{Engine, RawTurn, State};
#[test]
#[ignore]
fn find() {
    std::env::set_var("VICTRIS_STORE_BITS", "18");
    let part: u64 = std::env::var("PART").unwrap().parse().unwrap();
    let e = lasting(&Engine::shipped("arena-21"));
    let net = PvNet::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv/arena-21.json")).unwrap().widened();
    let mut x: u64 = 0x9E3779B97F4A7C15 ^ (part + 1).wrapping_mul(0xD1342543DE82EF95);
    let mut r = |n: u64| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; (x >> 20) % n };
    let from = std::time::Instant::now();
    let (mut n, mut near) = (0, 0);
    while from.elapsed().as_secs() < 75 {
        let us = [10 + r(4) as i32, 13 + r(5) as i32];
        let them = [us[0] - 6 + r(9) as i32, us[1] - 7 + r(8) as i32];
        let (hp, theirs) = (60 + 10 * r(5) as i32, 60 + 10 * r(7) as i32);
        let cd = [r(2) as i32 * 5, r(2) as i32 * 4, r(2) as i32 * 3, r(2) as i32 * 6];
        let s = made(e, us, them, hp, theirs, cd);
        if e.map.is_wall(them) || e.map.is_wall(us) || us == them { continue; }
        n += 1;
        let list: [Vec<RawTurn>; 2] = shares(e, &net, &PvConfig::default(), &s).map(|l| l.iter().map(|a| a.0).collect());
        let me = 1;
        let mut live = Live::new(e, &s, me, 20.0, None, false);
        let mut by: Vec<Vec<f64>> = Vec::new();
        for d in 3..=4 {
            let Some(v) = live.worth(d) else { break };
            let Some(l) = live.at_least(d, v, &list[me], &[0.5, 1.0, 4.0, 8.0], false) else { break };
            by.push(l);
        }
        if by.len() < 2 { continue; }
        let least = by[1].iter().copied().fold(f64::MAX, f64::min);
        let late = (0..list[me].len()).find(|i| by[0][*i] == 0.0 && by[1][*i] >= 4.0 && least == 0.0);
        let both = (0..list[me].len()).any(|i| by.iter().all(|l| l[i] >= 8.0));
        let gone = list[me].iter().position(|t| *t == RawTurn::step(4)).filter(|i| by[0][*i] >= 8.0 && by[1][*i] < 1.0);
        near += gone.is_some() as u32;
        if late.is_some() || (gone.is_some() && both) {
            println!("FOUND late {:?} gone {} both {both}: us {us:?} them {them:?} hp {hp} {theirs} cd {cd:?} of {} turns, {:.0} s", late.map(|i| list[me][i]), gone.is_some(), list[me].len(), from.elapsed().as_secs_f64());
        }
    }
    println!("looked at {n}, step south gone {near}");
}
fn made(e: &Engine, us: [i32; 2], them: [i32; 2], hp: i32, theirs: i32, cd: [i32; 4]) -> State {
    let mut s = e.new_match(7);
    s.tick = 40;
    s.fighters[1].pos = us; s.fighters[1].hp = hp; s.fighters[1].cd_dash = cd[0];
    s.fighters[0].pos = them; s.fighters[0].hp = theirs; s.fighters[0].cd_dash = cd[1];
    s.fighters[0].cd_attack[0] = cd[2]; s.fighters[1].cd_attack[0] = cd[3];
    s.pads.iter_mut().take(e.map.pads.len()).for_each(|p| p.available = true);
    s
}
