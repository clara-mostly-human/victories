//! What a position is still worth beyond the ticks that were solved, in hp to fighter `x`: who is sooner at each pad,
//! what is left of a power-up, and what was spent. The numbers were read from our real games against the main songbird (Dec 22:
//! solver-race/end-worth/README.md in the shared folder): with them a 3-tick answer foretells 25% of the next 30 ticks' hp, by
//! hp alone 13%. An exact answer counts hp inside its ticks only and treats all this as free.

use victris_engine::map::PadKind;
use victris_engine::state::{Fighter, NO_BUFF};
use victris_engine::step::zone_radius_at;
use victris_engine::{Engine, State};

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
    /// what standing outside the closing zone still costs
    pub zone: f64,
}

impl EndWorth {
    pub fn sum(&self) -> f64 {
        self.health + self.power_pads + self.power + self.waits + self.zone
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

/// Ticks `f` still stands outside the closing zone after `more` ticks from `tick`, going straight back in. Walls are not looked at.
fn outside(e: &Engine, tick: i32, f: &Fighter, more: i32) -> i32 {
    let c = e.map.center;
    let far = (f.pos[0] - c[0]).abs().max((f.pos[1] - c[1]).abs()) - zone_radius_at(&e.rules, &e.map, tick + more + 1);
    if far <= 0 {
        return 0;
    }
    let walk = f.cd_move.max(0) + 1 + 2 * (far - 1);
    let dash = f.cd_dash.max(0) + 1 + if far <= 3 { 0 } else { 2 * (far - 3) };
    (walk.min(dash) - more).max(0)
}

/// The worth at the end of the solved ticks when `more` of them are still to come after `s`, and both go on with what
/// they are at: every wait runs down by so much, and whoever is on the way to a pad gets so much nearer. (Of the turns that are as
/// good by hp the solver takes any, so the tiles its own ticks happen to end on say nothing of the way to a pad.) A pad one of them
/// can have within those ticks is left out: the hp it gives are in the answer.
pub fn end_worth(e: &Engine, s: &State, x: usize, more: i32) -> EndWorth {
    let mut w = EndWorth::default();
    if s.result.is_some() {
        return w;
    }
    for (pad, now) in e.map.pads.iter().zip(&s.pads) {
        let back = if now.available { 0 } else { (now.respawn_tick - s.tick).max(0) };
        let [a, b] = [x, 1 - x].map(|z| arrival(&s.fighters[z], pad.pos).max(back) - more);
        let (near, ahead) = (a.min(b), (a - b).abs());
        if near > 25 || ahead == 0 || more > 0 && near <= 0 {
            continue;
        }
        // (from tick 320 on the health pads lie outside the zone: who waits there loses more than the pad gives)
        let c = e.map.center;
        if (pad.pos[0] - c[0]).abs().max((pad.pos[1] - c[1]).abs()) > zone_radius_at(&e.rules, &e.map, s.tick + more + near) {
            continue;
        }
        let first = if a < b { x } else { 1 - x };
        let sign = if first == x { 1.0 } else { -1.0 };
        if pad.kind == PadKind::Health {
            let most = match near {
                ..=5 => 17.0,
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
                    (..=5, 1..=3) => 2.5,
                    (..=5, _) => 4.5,
                    (_, 1..=3) => 2.0,
                    _ => 3.5,
                };
        }
    }
    let of = |f: &Fighter| {
        let left = if f.power_until == NO_BUFF { 0 } else { (f.power_until - s.tick - more).max(0) };
        let wait = |cd: i32| (cd - more).max(0) as f64;
        (0.15 * left as f64, -(0.5 * wait(f.cd_dash) + 0.1 * wait(f.cd_attack[0]) + 0.4 * wait(f.cd_attack[1]) + 0.25 * wait(f.cd_attack[2])))
    };
    let (us, them) = (of(&s.fighters[x]), of(&s.fighters[1 - x]));
    w.power = us.0 - them.0;
    w.waits = us.1 - them.1;
    let [ours, theirs] = [x, 1 - x].map(|z| outside(e, s.tick, &s.fighters[z], more));
    w.zone = e.rules.zone.damage_base as f64 * (theirs - ours) as f64;
    w
}

#[cfg(test)]
mod tests {
    use super::end_worth;
    use victris_engine::map::PadKind;
    use victris_engine::step::zone_radius_at;
    use victris_engine::turn::{DirIn, RawTurn};
    use victris_engine::{Engine, State};

    /// Both on open ground beside a health pad that is stocked, `far` tiles west of it, and hurt.
    fn beside_a_pad(e: &Engine, far: [i32; 2]) -> (State, [i32; 2]) {
        let mut s = e.new_match(1);
        s.tick = 100;
        let pad = e.map.pads.iter().position(|p| p.kind == PadKind::Health).unwrap();
        let at = e.map.pads[pad].pos;
        for (i, p) in s.pads.iter_mut().enumerate() {
            (p.available, p.respawn_tick) = (i == pad, 100_000);
        }
        for (f, d) in s.fighters.iter_mut().zip(far) {
            f.pos = [at[0] - d, at[1]];
            f.hp = 90;
        }
        (s, at)
    }

    #[test]
    fn the_sooner_one_at_a_pad_has_its_worth() {
        let e = Engine::shipped("arena-21");
        let (s, _) = beside_a_pad(&e, [5, 8]);
        let [us, them] = [0, 1].map(|x| end_worth(&e, &s, x, 0));
        assert!(us.health > 0.0, "{us:?}");
        assert_eq!(us.sum(), -them.sum());
        // one that misses nothing gets nothing from it
        let mut full = s;
        full.fighters[0].hp = e.rules.max_hp;
        assert_eq!(end_worth(&e, &full, 0, 0).health, 0.0);
    }

    /// Said some ticks before the end it is what it comes to at the end, when both go on with what they are at.
    #[test]
    fn said_ahead_it_is_what_it_comes_to() {
        let e = Engine::shipped("arena-21");
        let (mut s, _) = beside_a_pad(&e, [6, 9]);
        s.fighters[0].cd_attack[1] = 7;
        s.fighters[1].cd_dash = 12;
        s.fighters[0].cd_dash = 20;
        for more in 1..=5 {
            let ahead = end_worth(&e, &s, 0, more);
            let mut t = s;
            for _ in 0..more {
                let turns = [0, 1].map(|x: usize| if t.fighters[x].cd_move == 0 { RawTurn { mv: DirIn::Dir(2), ..RawTurn::IDLE } } else { RawTurn::IDLE });
                e.step(&mut t, &turns);
            }
            let then = end_worth(&e, &t, 0, 0);
            assert!((ahead.sum() - then.sum()).abs() < 1e-9, "{more} ticks ahead {ahead:?}, then {then:?}");
        }
    }

    /// Once the zone has closed over a pad nobody has anything from it, and who stands outside loses by it.
    #[test]
    fn the_closed_zone_takes_the_pads_away() {
        let e = Engine::shipped("arena-21");
        let (mut s, at) = beside_a_pad(&e, [5, 8]);
        let c = e.map.center;
        let far = (at[0] - c[0]).abs().max((at[1] - c[1]).abs());
        s.tick = (0..600).find(|t| zone_radius_at(&e.rules, &e.map, *t) < far).expect("the zone closes over it");
        for f in &mut s.fighters {
            f.pos = c;
        }
        s.fighters[0].pos = at;
        for more in [0, 2] {
            assert_eq!(end_worth(&e, &s, 0, more).health, 0.0);
        }
        // one tile outside: a tick to get back in, and that is all when more ticks than that are to come
        assert_eq!(end_worth(&e, &s, 0, 0).zone, -(e.rules.zone.damage_base as f64));
        assert_eq!(end_worth(&e, &s, 0, 2).zone, 0.0);
    }

    /// A pad one of them can have before the end is in the answer's hp, not in this.
    #[test]
    fn a_pad_within_the_solved_ticks_is_left_out() {
        let e = Engine::shipped("arena-21");
        let (s, _) = beside_a_pad(&e, [2, 9]);
        assert!(end_worth(&e, &s, 0, 0).health > 0.0);
        assert_eq!(end_worth(&e, &s, 0, 4).health, 0.0);
    }
}
