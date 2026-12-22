//! What a position is still worth beyond the ticks that were solved, in hp to fighter `x`: read off our ladder games of Dec 20 to 22, 2026
//! ("Find how to beat songbird", solver-race/end-worth in the project's files).
//! Add it to the hp worth of the position the solved ticks END in, never to that of the start.

use victris_engine::map::PadKind;
use victris_engine::state::{Fighter, NO_BUFF};
use victris_engine::{Engine, RawTurn, State};

/// The parts one by one, so that each can be left out or weighed.
#[derive(Clone, Copy, Debug, Default)]
pub struct EndWorth {
    /// who is sooner at each health pad
    pub health: f64,
    /// who is sooner at each power pad
    pub power_pads: f64,
    /// ticks of power-up left
    pub power: f64,
    /// what has to be waited for: dash, frost, gun, push
    pub waits: f64,
}

impl EndWorth {
    pub fn sum(&self) -> f64 {
        self.health + self.power_pads + self.power + self.waits
    }
}

/// Ticks until `f` can stand on `at`: the quicker of walking there and one dash with walking. Walls are not looked at.
pub fn arrival(f: &Fighter, at: [i32; 2]) -> i32 {
    let d = (f.pos[0] - at[0]).abs().max((f.pos[1] - at[1]).abs());
    if d == 0 {
        return 0;
    }
    let walk = f.cd_move.max(0) + 1 + 2 * (d - 1);
    let dash = f.cd_dash.max(0) + 1 + if d <= 3 { 0 } else { 2 * (d - 3) };
    walk.min(dash)
}

pub fn end_worth(e: &Engine, s: &State, x: usize) -> EndWorth {
    let mut w = EndWorth::default();
    if s.result.is_some() {
        return w;
    }
    for (pad, now) in e.map.pads.iter().zip(&s.pads) {
        let back = if now.available { 0 } else { (now.respawn_tick - s.tick).max(0) };
        let [a, b] = [x, 1 - x].map(|z| arrival(&s.fighters[z], pad.pos).max(back));
        let (near, ahead) = (a.min(b), (a - b).abs());
        if near > 25 || ahead == 0 {
            continue;
        }
        let first = if a < b { x } else { 1 - x };
        let sign = if first == x { 1.0 } else { -1.0 };
        if pad.kind == PadKind::Health {
            let most = match near {
                0..=5 => 17.0,
                6..=9 => 12.0,
                10..=14 => 10.0,
                _ => 7.0,
            };
            // (a pad gives 32 hp: who misses less gets less)
            let room = (130 - s.fighters[first].hp).clamp(0, 32) as f64 / 32.0;
            w.health += sign * most * room * if ahead <= 3 { 0.8 } else { 1.0 };
        } else {
            w.power_pads += sign
                * match (near, ahead) {
                    (0..=5, 1..=3) => 2.5,
                    (0..=5, _) => 4.5,
                    (_, 1..=3) => 2.0,
                    _ => 3.5,
                };
        }
    }
    let of = |f: &Fighter| {
        let left = if f.power_until == NO_BUFF { 0 } else { (f.power_until - s.tick).max(0) };
        let wait = 0.5 * f.cd_dash.max(0) as f64 + 0.1 * f.cd_attack[0].max(0) as f64 + 0.4 * f.cd_attack[1].max(0) as f64 + 0.25 * f.cd_attack[2].max(0) as f64;
        (0.15 * left as f64, -wait)
    };
    let (us, them) = (of(&s.fighters[x]), of(&s.fighters[1 - x]));
    w.power = us.0 - them.0;
    w.waits = us.1 - them.1;
    w
}

/// By how much each of the turns `ours` leaves fighter `x` better off than its best mix does, against the other's best mix, in what the
/// solved ticks do not count (`end_worth` after the turn is played; the way to a pad is in it from the first step). Never less than 0:
/// it is for sparing a turn, not for refusing one. `mixes`: ours first.
pub fn spared(e: &Engine, s: &State, x: usize, ours: &[RawTurn], mixes: &[Vec<(RawTurn, f32)>; 2]) -> Vec<f64> {
    // (one that may die within the ticks: the hp decide)
    if s.fighters[x].hp <= DYING {
        return vec![0.0; ours.len()];
    }
    let of = |t: &RawTurn| -> f64 {
        let (mut sum, mut all) = (0.0, 0.0);
        for (o, w) in &mixes[1] {
            let mut pair = [*t; 2];
            pair[1 - x] = *o;
            let mut next = *s;
            e.step(&mut next, &pair);
            sum += *w as f64 * end_worth(e, &next, x).sum();
            all += *w as f64;
        }
        sum / f64::max(all, 1e-9)
    };
    let all: f64 = mixes[0].iter().map(|m| m.1 as f64).sum();
    let best = mixes[0].iter().map(|(t, w)| *w as f64 * of(t)).sum::<f64>() / all.max(1e-9);
    ours.iter().map(|t| (of(t) - best).max(0.0)).collect()
}

/// hp up to which no turn is spared.
const DYING: i32 = 30;
