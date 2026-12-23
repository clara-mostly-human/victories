//! reachcheck MAP FILES.own...: at real lesson positions with the other in sight and the frost ready, every step, dash and standing still with a frost at the other's tile: does the engine take it, and is it on the
//! search's list, without and with `pvnet::REACH`? Counts: by the kind of turn, taken and listed, taken and not listed, not taken and listed.
use victris_engine::observe::can_see;
use victris_engine::ownlog::Game;
use victris_engine::pvnet::{turns_full, REACH};
use victris_engine::state::FState;
use victris_engine::{Engine, RawTurn};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let mut n = [[[0u32; 3]; 2]; 3];
    let mut list = Vec::new();
    for f in &a[1..] {
        for g in Game::read_all(&std::fs::read(f).unwrap()) {
            for r in &g.recs {
                let (s, x) = (&r.s, r.me as usize);
                let (f, o) = (&s.fighters[x], &s.fighters[1 - x]);
                if f.state != FState::Idle || f.cd_attack[0] > 0 || !can_see(&e.rules, &e.map, f.pos, o.pos) { continue; }
                for k in 0..17usize {
                    let t = match k { 0 => RawTurn::IDLE, 1..=8 => RawTurn::step(k as u8 - 1), _ => RawTurn::dash(k as u8 - 9) };
                    if (1..=8).contains(&k) && (f.cd_move > 0 || e.map.step_blocked(f.pos, k as u8 - 1)) || k > 8 && f.cd_dash > 0 { continue; }
                    let t = t.with_attack(0, o.pos);
                    let (mut v, mut p) = (*s, [RawTurn::IDLE; 2]);
                    p[x] = t;
                    e.step(&mut v, &p);
                    let taken = v.fighters[x].cd_attack[0] > 0;
                    for (j, c) in [3, 3 + REACH].into_iter().enumerate() {
                        turns_full(&e, s, x, &[], c, &mut list);
                        let on = list.contains(&t);
                        let c = &mut n[if k == 0 { 0 } else if k < 9 { 1 } else { 2 }][j];
                        if taken && on { c[0] += 1 } else if taken { c[1] += 1 } else if on { c[2] += 1 }
                    }
                }
            }
        }
    }
    for (k, c) in ["stay", "step", "dash"].iter().zip(n) { println!("{} {k}: without {:?}, with {:?} (taken and listed, taken not listed, listed not taken)", a[0], c[0], c[1]); }
}
