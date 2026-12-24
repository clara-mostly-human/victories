//! Getting out of the way of the shots a fighter sees.

use crate::geom::{DIR_VEC, P};
use crate::observe::can_see;
use crate::state::{FState, State};
use crate::step::fly_on;
use crate::turn::{DirIn, RawTurn};
use crate::Engine;

/// What a turn does with its feet: 0 stay, 1 to 8 a step, 9 to 16 a dash.
pub fn feet(t: &RawTurn) -> usize {
    match (t.dash, t.mv) {
        (DirIn::Dir(d), _) => 9 + (d as usize & 7),
        (_, DirIn::Dir(d)) => 1 + (d as usize & 7),
        _ => 0,
    }
}

/// Which of fighter `f`'s 17 ways to use its feet this tick (`feet`) still get it past every shot of the other that is in its sight now,
/// the other standing: with that alone, or with one step or one dash more as soon as it is ready. None: no such shot would hit it where it stands, or
/// nothing it can do gets it out.
pub fn ways_out(e: &Engine, s: &State, f: usize) -> Option<[bool; 17]> {
    ways_past(e, s, f, false)
}

/// `ways_out`, and with `into` also where no such shot would hit it as it stands: the ways that are not among them then are those
/// that take it into the line of a shot it sees, too late to leave it again. None: all of them get it past.
pub fn ways_past(e: &Engine, s: &State, f: usize, into: bool) -> Option<[bool; 17]> {
    const DEEP: usize = 9;
    let (rules, map, me) = (&e.rules, &e.map, &s.fighters[f]);
    if s.n_projectiles == 0 || me.state != FState::Idle || me.invulnerable {
        return None;
    }
    // the tiles those shots cross, tick by tick
    let mut crossed: Vec<(usize, P)> = Vec::new();
    let mut tiles = Vec::new();
    for p in s.projectiles() {
        if p.owner as usize == f || !can_see(rules, map, me.pos, p.pos) {
            continue;
        }
        let mut p = *p;
        for k in 0..DEEP {
            let flies = fly_on(map, &mut p, &mut tiles);
            crossed.extend(tiles.iter().map(|t| (k, *t)));
            if !flies {
                break;
            }
        }
    }
    if crossed.is_empty() || !into && !crossed.iter().any(|c| c.1 == me.pos) {
        return None;
    }
    // is a fighter on `at` from tick `a` to before tick `b` missed?
    let clear = |at: P, a: usize, b: usize| !crossed.iter().any(|c| c.1 == at && c.0 >= a && c.0 < b);
    let there = s.fighters[1 - f];
    let step = |at: P, d: u8| {
        let to = [at[0] + DIR_VEC[d as usize][0], at[1] + DIR_VEC[d as usize][1]];
        (!map.step_blocked(at, d) && !(there.alive && there.pos == to)).then_some(to)
    };
    // (a dash against a wall goes nowhere, but no shot hits it in that tick either)
    let dash = |at: P, d: u8| {
        let mut to = at;
        for _ in 0..rules.dash_distance {
            match step(to, d) {
                Some(next) => to = next,
                None => break,
            }
        }
        to
    };
    // from tick `k` on, on `at`, its step ready at tick `m`, its dash at tick `n`
    let later = |at: P, k: usize, m: usize, n: usize| {
        let (m, n) = (m.max(k), n.max(k));
        clear(at, k, DEEP)
            || clear(at, k, m) && (0..8).any(|d| step(at, d).is_some_and(|to| clear(to, m, DEEP)))
            || clear(at, k, n) && (0..8).any(|d| clear(dash(at, d), n + 1, DEEP))
    };
    let (walks, dashes) = (me.cd_move.max(0) as usize, me.cd_dash.max(0) as usize);
    let mut out = [false; 17];
    out[0] = clear(me.pos, 0, 1) && later(me.pos, 1, walks, dashes);
    for d in 0..8u8 {
        out[1 + d as usize] = match step(me.pos, d) {
            Some(to) if walks == 0 => clear(to, 0, 1) && later(to, 1, rules.move_cooldown.max(0) as usize, dashes),
            _ => out[0],
        };
        // no shot hits a fighter in the tick of its dash
        out[9 + d as usize] = if dashes == 0 {
            let up = 1 + rules.dash_recovery.max(0) as usize;
            later(dash(me.pos, d), 1, walks.max(up), rules.dash_cooldown.max(0) as usize)
        } else {
            out[0]
        };
    }
    (out.contains(&true) && !(into && out == [true; 17])).then_some(out)
}
