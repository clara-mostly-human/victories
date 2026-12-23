//! A turn by the three layers: what the tactics find for each of our moves (`crossing`: setups and pads we get to, setups on
//! us they get to), what the move costs right away, and the strategy's nudge (`modes`). The move with the most is played.
//! Everything each layer said is kept (`Weighed`), so that a bad move can be traced to the layer that made it.

use crate::crossing::{Crossing, Look};
use crate::habits::{self, may, Part};
use crate::modes::Mode;
use crate::movemap::{turn_of, GOS};
use crate::state::State;
use crate::step::zone_radius_at;
use crate::turn::AttackIn;
use crate::{geom::chebyshev, Engine, RawTurn};

/// One of our moves and what each layer says of it, in hp.
#[derive(Clone, Debug)]
pub struct Weighed {
    pub go: usize,
    /// the setup that is on now and is started with this move: what it wins and its turn
    pub start: Option<(f32, RawTurn)>,
    /// setups and pads we can expect to get to from there, and those they can expect to get to on us
    pub ours: f32,
    pub theirs: f32,
    /// shots and frost in the air that it runs into, and the zone
    pub air: f32,
    pub zone: f32,
    /// what it gives up within 3 ticks by the exact solver, where that was asked
    pub risk: f32,
    pub nudge: f32,
}

impl Weighed {
    pub fn tactics(&self) -> f32 {
        self.start.map_or(self.ours, |s| s.0.max(self.ours)) - self.theirs - self.air - self.zone - self.risk
    }
    pub fn total(&self) -> f32 {
        self.tactics() + self.nudge
    }
}

/// A turn worked out: the moves, the best first.
pub struct Turn {
    pub mode: Mode,
    pub list: Vec<Weighed>,
    /// what we look for and what they do
    pub looks: [Look; 2],
}

/// Fighter `x` of `s`, the other in sight or taken to be where `s` has it. `all`: the weights of `Part::All` for the
/// other's move of this very turn. None: one of the two is dead, stunned or slowed.
pub fn turn(c: &Crossing, e: &Engine, s: &State, x: usize, all: &[f32]) -> Option<Turn> {
    if s.result.is_some() || s.fighters.iter().any(|f| !f.alive) {
        return None;
    }
    let looks = std::thread::scope(|sc| {
        let ours = sc.spawn(|| c.look(e, s, x));
        let theirs = c.look(e, s, 1 - x);
        Some([ours.join().unwrap()?, theirs?])
    })?;
    let moves = habits::marks(c.facts, e, s, 1 - x, s.fighters[x].pos, Part::All);
    let replies: Vec<(usize, f32)> = moves.iter().map(|m| m.0).zip(habits::odds(all, &moves)).collect();
    let mode = Mode::of(c.facts, e, s, x);
    let nudges = mode.nudges(c.facts, e, s, x);
    let air = c.facts.air(e, s, x);
    let on = c.pack.on(s, x);
    // (of a setup's turns the likeliest)
    let start = on.and_then(|on| c.pack.turns(on).into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).map(|t| (c.pack.win(on).net, t.1)));
    let mut list: Vec<Weighed> = (0..GOS)
        .filter(|g| may(e, s, x, *g))
        .map(|go| {
            let mean = |f: &dyn Fn(usize) -> f32| replies.iter().map(|(g, p)| p * f(*g)).sum::<f32>();
            let mut n = *s;
            let mut both = [RawTurn::IDLE; 2];
            both[x] = turn_of(go);
            e.step(&mut n, &both);
            Weighed {
                go,
                start: start.filter(|t| crate::stayout::go_of(&t.1) == go),
                ours: mean(&|g| c.after(&looks[0], go, g)),
                theirs: mean(&|g| c.after(&looks[1], g, go)),
                air: air.iter().filter(|a| a.out[go] == Some(false)).map(|a| a.hp as f32).sum(),
                zone: zone(e, &n, x),
                risk: 0.0,
                nudge: nudges[go],
            }
        })
        .collect();
    list.sort_by(|a, b| b.total().total_cmp(&a.total()).then(a.go.cmp(&b.go)));
    Some(Turn { mode, list, looks })
}

/// The hp fighter `i` loses to the zone if it goes straight back in, a step in two ticks, where it is out of it now or will
/// be when it next closes.
fn zone(e: &Engine, s: &State, i: usize) -> f32 {
    let (z, f) = (&e.rules.zone, &s.fighters[i]);
    let far = chebyshev(f.pos, e.map.center);
    let a_tick = (z.damage_base + z.damage_step * f.ticks_outside.div_euclid(z.damage_step_ticks)) as f32;
    let ticks = (0..=ZONE_AHEAD).map(|t| 2 * (far - zone_radius_at(&e.rules, &e.map, s.tick + t)) - t).max().unwrap_or(0);
    ticks.max(0) as f32 * a_tick
}

/// How many ticks ahead the zone is looked at.
const ZONE_AHEAD: i32 = 24;

/// The attack of a turn, its place in the rules.
pub fn attack_of(t: &RawTurn) -> Option<usize> {
    if let AttackIn::Named { attack, .. } = t.attack { Some(attack as usize) } else { None }
}
