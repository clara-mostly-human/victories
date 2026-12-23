//! A turn by the three layers: what the tactics find for each of our moves (`crossing`: setups and pads we get to, setups on
//! us they get to), what the move costs right away, and the strategy's nudge (`modes`). The move with the most is played.
//! Everything each layer said is kept (`Weighed`), so that a bad move can be traced to the layer that made it.

use crate::crossing::{mean, Crossing, Look};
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
    /// setups and pads we can expect to get to from there: with the other moving by its habits, and what is left of that
    /// when it does its best to get away
    pub ours: f32,
    pub sure: f32,
    /// those they can expect to get to on us, them playing their best and us getting away as well as we can
    pub theirs: f32,
    /// shots and frost in the air that it runs into
    pub air: f32,
    /// what the zone takes until we are back in; 0 where we looked ahead, there it is in `ours`
    pub zone: f32,
    /// what the exact solver of the next 3 ticks says it gives up, both playing their best, shots in the air and shots
    /// to come in it, and the turn it means; false: its time was over, it gives up that much or more. None: not looked at
    pub gives: Option<(f32, RawTurn, bool)>,
    pub nudge: f32,
    /// what the tactics make of all that (`settle`)
    pub tactics: f32,
}

impl Weighed {
    /// The many ticks ahead: what we get into, what they get into, the zone.
    pub fn deep(&self) -> f32 {
        self.start.map_or(self.ours, |s| s.0.max(self.ours)) - self.theirs - self.zone
    }
    pub fn total(&self) -> f32 {
        self.tactics + self.nudge
    }
}

/// Puts the parts of the moves together and the best first. The same hit can show in both, in the look many ticks ahead and
/// in the next 3 by the exact solver, so a move is behind the best one by the larger of what the two say, not by both.
pub fn settle(list: &mut [Weighed]) {
    let most = list.iter().map(Weighed::deep).fold(f32::MIN, f32::max);
    // (a move the solver had no time to finish counts as giving up what the worst finished one does: it must not come out on
    // top because nobody looked)
    let worst = list.iter().filter_map(|w| w.gives.filter(|g| g.2)).map(|g| g.0).reduce(f32::max);
    for w in list.iter_mut() {
        w.tactics = match (&w.gives, worst) {
            (Some((hp, _, true)), _) => w.deep().min(most - hp),
            (g, Some(worst)) => w.deep().min(most - g.map_or(worst, |g| g.0.max(worst))),
            (_, None) => w.deep() - w.air,
        };
    }
    list.sort_by(|a, b| b.total().total_cmp(&a.total()).then(a.go.cmp(&b.go)));
}

/// A turn worked out: the moves, the best first.
pub struct Turn {
    pub mode: Mode,
    pub list: Vec<Weighed>,
    /// what we look for with them moving by habit, the same with them at their best, and what they look for; None: one of the two is stunned or slowed, which the map does not know
    pub looks: Option<[Look; 3]>,
}

/// Fighter `x` of `s`, the other in sight or taken to be where `s` has it. `all`: the weights of `Part::All` for the
/// other's move of this very turn. None: one of the two is dead.
pub fn turn(c: &Crossing, e: &Engine, s: &State, x: usize, all: &[f32]) -> Option<Turn> {
    if s.result.is_some() || s.fighters.iter().any(|f| !f.alive) {
        return None;
    }
    let looks = std::thread::scope(|sc| {
        let ours = sc.spawn(|| c.look(e, s, x, false));
        let sure = sc.spawn(|| c.look(e, s, x, true));
        let theirs = c.look(e, s, 1 - x, true);
        Some([ours.join().unwrap()?, sure.join().unwrap()?, theirs?])
    });
    let moves = habits::marks(c.facts, e, s, 1 - x, s.fighters[x].pos, Part::All);
    let replies: Vec<(usize, f32)> = moves.iter().map(|m| m.0).zip(habits::odds(all, &moves)).collect();
    let mode = Mode::of(c.facts, e, s, x);
    let nudges = mode.nudges(c.facts, e, s, x);
    let air = c.facts.air(e, s, x);
    let on = c.pack.on(s, x);
    // (of a setup's turns the likeliest)
    let start = on.and_then(|on| c.pack.turns(on).into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).map(|t| (c.pack.win(on).net, t.1)));
    let best = looks.as_ref().map_or([[0.0; GOS]; 2], |l| [c.both(&l[1])[0], c.both(&l[2])[1]]);
    let mut list: Vec<Weighed> = (0..GOS)
        .filter(|g| may(e, s, x, *g))
        .map(|go| {
            let mut n = *s;
            let mut both = [RawTurn::IDLE; 2];
            both[x] = turn_of(go);
            e.step(&mut n, &both);
            Weighed {
                go,
                start: start.filter(|t| crate::stayout::go_of(&t.1) == go),
                ours: looks.as_ref().map_or(0.0, |l| mean(c.clear, replies.iter().map(|(g, p)| { let (hp, on) = c.after_on(&l[0], go, *g); (*p, hp, on) }))),
                sure: best[0][go],
                theirs: best[1][go],
                air: air.iter().filter(|a| a.out[go] == Some(false)).map(|a| a.hp as f32).sum(),
                zone: if looks.is_some() { 0.0 } else { zone(e, &n, x) },
                gives: None,
                nudge: nudges[go],
                tactics: 0.0,
            }
        })
        .collect();
    settle(&mut list);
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
