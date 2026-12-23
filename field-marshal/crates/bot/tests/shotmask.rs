//! The shot mask against the game engine: what each of the 17 moves costs because of the shots in the air,
//! found by playing every way to go on. `POSITIONS=20000 SEED=7 TICKS=7 cargo test --release --test shotmask -- --nocapture`
//! for more of them, over 2 to 7 ticks, with the time a position takes.

use marshal::shotmask::{costs_with_frost, Air, DYING};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use victris_engine::state::FState;
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, State};

struct Dice(u64);
impl Dice {
    fn of(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % n
    }
}

fn moves() -> Vec<RawTurn> {
    std::iter::once(RawTurn::IDLE).chain((0..8).map(RawTurn::step)).chain((0..8).map(RawTurn::dash)).collect()
}

/// The least hp fighter `x` loses in `ticks` ticks when it begins with `first` and the other stands still:
/// every way played by the engine (those that come to the same place alike are kept once, the best of them).
fn least(e: &Engine, s: &State, x: usize, first: RawTurn, ticks: u32) -> i32 {
    let at = s.fighters[x].hp;
    let play = |s: &State, t: RawTurn| {
        let (mut c, mut both) = (*s, [RawTurn::IDLE; 2]);
        both[x] = t;
        e.step(&mut c, &both);
        c
    };
    let mut least = i32::MAX;
    let mut ways = vec![play(s, first)];
    for k in 1..=ticks {
        let mut next: HashMap<_, State> = HashMap::new();
        for s in ways {
            let f = &s.fighters[x];
            if f.hp <= 0 {
                least = least.min(at + DYING);
                continue;
            }
            if k == ticks || s.result.is_some() {
                least = least.min(at - f.hp);
                continue;
            }
            for t in moves().into_iter().filter(|t| *t == RawTurn::IDLE || f.state == FState::Idle) {
                let c = play(&s, t);
                let g = &c.fighters[x];
                let shots = c.projectiles().iter().fold(0u32, |a, p| a | 1 << p.id % 32);
                let pads = c.pads.iter().fold(0u32, |a, p| a << 1 | p.available as u32);
                let k = (g.pos, g.cd_move, g.cd_dash.min(9), g.state == FState::Idle, g.state_end, shots, pads);
                next.entry(k).and_modify(|o| if o.fighters[x].hp < g.hp { *o = c }).or_insert(c);
            }
        }
        ways = next.into_values().collect();
    }
    least
}

/// `s` without the shots of fighter `by` (2: of either).
fn without(s: &State, by: usize) -> State {
    let mut t = *s;
    let kept: Vec<_> = s.projectiles().iter().filter(|p| by != 2 && p.owner as usize != by).copied().collect();
    t.projectiles[..kept.len()].copy_from_slice(&kept);
    t.n_projectiles = kept.len() as u8;
    t
}

/// Positions of games in which both step, dash and shoot at each other at random, with a shot in the air.
fn positions(e: &Engine, dice: &mut Dice, n: usize) -> Vec<State> {
    let slot = |name: &str| e.rules.attacks.iter().position(|a| a.name == name).unwrap() as u8;
    let (gun, frost, push) = (slot("ranged"), slot("frostburst"), slot("repulsor"));
    let mut out = Vec::new();
    while out.len() < n {
        let mut s = e.new_match(dice.of(1 << 30) as i64);
        while s.result.is_none() && out.len() < n {
            let both = [0, 1].map(|i| {
                let them = s.fighters[1 - i].pos;
                let near = [them[0] + dice.of(3) as i32 - 1, them[1] + dice.of(3) as i32 - 1];
                let t = match dice.of(8) {
                    0 => RawTurn::IDLE,
                    1 => RawTurn::dash(dice.of(8) as u8),
                    // (towards the other more often than not)
                    2..=4 => {
                        let to = |a: i32, b: i32| (b - a).signum();
                        let d = [to(s.fighters[i].pos[0], them[0]), to(s.fighters[i].pos[1], them[1])];
                        RawTurn::step(victris_engine::geom::DIR_VEC.iter().position(|v| *v == d).unwrap_or(0) as u8)
                    }
                    _ => RawTurn::step(dice.of(8) as u8),
                };
                match dice.of(6) {
                    0 => t.with_attack(frost, near),
                    1 => t.with_burst(push),
                    2..=4 => t.with_attack(gun, near),
                    _ => t,
                }
            });
            e.step(&mut s, &both);
            if s.result.is_none() && s.n_projectiles > 0 && dice.of(3) == 0 {
                let mut t = s;
                // some of them low
                for f in &mut t.fighters {
                    if dice.of(3) == 0 {
                        f.hp = 1 + dice.of(40) as i32;
                    }
                }
                out.push(t);
            }
        }
    }
    out
}

#[test]
fn the_same_as_the_engine() {
    check(false);
}

/// The same laid on an answer without the frost in the air.
#[test]
fn the_same_as_the_engine_with_frost() {
    check(true);
}

fn check(frost: bool) {
    let opt = |name: &str, or: usize| std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
    let (n, mut dice) = (opt("POSITIONS", 90), Dice(opt("SEED", 5) as u64 * 0x9E37_79B9 + 1));
    let most = opt("TICKS", 4);
    let (mut asked, mut costly, mut wrong, mut took) = (0, 0, 0, Duration::ZERO);
    for map in ["columns-21", "pillars-21", "arena-21"] {
        let e = Engine::shipped(map);
        for s in positions(&e, &mut dice, n / 3) {
            let ticks = 2 + dice.of(most - 1) as u32;
            let x = dice.of(2);
            // (for the engine the game ends when the other dies, by a shot or frost of `x`: no matter of the mask's)
            let mut s = s;
            s.fighters[1 - x].hp = e.rules.max_hp;
            let (mut with, mut bare) = (without(&s, x), without(&s, 2));
            if frost {
                // (frost of its own takes nothing from it: left out, as its shots are)
                let theirs: Vec<_> = s.areas().iter().filter(|a| a.owner as usize != x).copied().collect();
                with.areas[..theirs.len()].copy_from_slice(&theirs);
                (with.n_areas, bare.n_areas) = (theirs.len() as u8, 0);
            }
            let t0 = Instant::now();
            let costs = if frost { costs_with_frost(&e, &with, x, ticks) } else { Air::new(&e, &with, ticks).costs(x) };
            took += t0.elapsed();
            if with.n_projectiles == 0 && (!frost || with.n_areas == 0) {
                assert_eq!(costs, [0; 17]);
                continue;
            }
            let f = &s.fighters[x];
            for (m, t) in moves().into_iter().enumerate() {
                let t = if f.state == FState::Idle { t } else { RawTurn::IDLE };
                let is = least(&e, &with, x, t, ticks) - least(&e, &bare, x, t, ticks);
                asked += 1;
                costly += (is > 0) as usize;
                if is != costs[m] {
                    wrong += 1;
                    if wrong <= 5 {
                        eprintln!("{map} tick {} seat {x} move {m} over {ticks} ticks: {} by the mask, {is} by the engine: {:?} {:?} {:?} zone {}", s.tick, costs[m], s.fighters, with.projectiles(), s.areas(), s.zone_radius);
                    }
                }
            }
        }
    }
    eprintln!("{asked} moves, {costly} cost something, {wrong} differ, {:.1} microseconds a position", took.as_secs_f64() * 1e6 / n as f64);
    assert_eq!(wrong, 0);
}
