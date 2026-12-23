//! A turn by the three layers: what the tactics find for each way to play it, a move with one of our weapons or none (`crossing::onepass`:
//! setups, pads and shots, ours and theirs), what the exact solver of the next ticks says it gives up, and the strategy's nudge
//! (`modes`). The way with the most is played. Everything each layer said is kept (`Weighed`), so that a bad move can be
//! traced to the layer that made it.

use crate::crossing::onepass::{first, First, OnePass};
use crate::habits::{self, Part};
use crate::geom::P;
use crate::modes::Mode;
use crate::movemap::turn_of;
use crate::setupbook::weapons;
use crate::state::State;
use crate::stayout::go_of;
use crate::turn::{AttackIn, TargetIn};
use crate::{Engine, RawTurn};

/// One way to play the turn and what each layer says of it, in hp.
#[derive(Clone, Debug)]
pub struct Weighed {
    pub go: usize,
    pub attack: Option<usize>,
    /// where the frost is thrown
    pub aim: Option<P>,
    /// the setup of ours that is on now and is started like this: its turn
    pub start: Option<RawTurn>,
    /// what we can expect to get and what they get, many ticks ahead
    pub ours: f32,
    pub theirs: f32,
    /// what the exact solver of the next ticks says it gives up, both playing their best, and the turn it means; false: its
    /// time was over, it gives up that much or more. None: not looked at
    pub gives: Option<(f32, RawTurn, bool)>,
    pub nudge: f32,
    /// what the tactics make of all that (`settle`)
    pub tactics: f32,
}

impl Weighed {
    /// The many ticks ahead.
    pub fn deep(&self) -> f32 {
        self.ours - self.theirs
    }
    pub fn total(&self) -> f32 {
        self.tactics + self.nudge
    }
}

/// Puts the parts together and the best first. The same hit can show in both, in the look many ticks ahead and in the next
/// ticks by the exact solver, so a way is behind the best one by the larger of what the two say, not by both.
pub fn settle(list: &mut [Weighed]) {
    let most = list.iter().map(Weighed::deep).fold(f32::MIN, f32::max);
    // (a way the solver had no time to finish counts as giving up what the worst finished one does: it must not come out on
    // top because nobody looked)
    let worst = list.iter().filter_map(|w| w.gives.filter(|g| g.2)).map(|g| g.0).reduce(f32::max);
    for w in list.iter_mut() {
        w.tactics = match (&w.gives, worst) {
            (Some((hp, _, true)), _) => w.deep().min(most - hp),
            (g, Some(worst)) => w.deep().min(most - g.map_or(worst, |g| g.0.max(worst))),
            (_, None) => w.deep(),
        };
    }
    list.sort_by(|a, b| b.total().total_cmp(&a.total()).then((a.attack, a.go).cmp(&(b.attack, b.go))));
}

/// A turn worked out: the ways to play it, the best first.
pub struct Turn {
    pub mode: Mode,
    pub list: Vec<Weighed>,
    /// how likely each move of the other's is this turn
    pub replies: Vec<(usize, f32)>,
}

/// Fighter `x` of `s`, the other in sight or taken to be where `s` has it. `all`: the weights of `Part::All` for the
/// other's move of this very turn. None: one of the two is dead.
pub fn turn(o: &OnePass, e: &Engine, s: &State, x: usize, all: &[f32], threads: usize) -> Option<Turn> {
    if s.result.is_some() || s.fighters.iter().any(|f| !f.alive) {
        return None;
    }
    let c = o.c;
    let moves = habits::marks(c.facts, e, s, 1 - x, s.fighters[x].pos, Part::All);
    let replies: Vec<(usize, f32)> = moves.iter().map(|m| m.0).zip(habits::odds(all, &moves)).collect();
    let mode = Mode::of(c.facts, e, s, x);
    let nudges = mode.nudges(c.facts, e, s, x);
    let ways = o.ways(e, s, x, &replies, threads);
    let mut list: Vec<Weighed> = ways.into_iter().map(|w| Weighed { go: w.go, attack: w.attack, aim: w.aim, start: None, ours: w.ours, theirs: w.theirs, gives: None, nudge: nudges[w.go], tactics: 0.0 }).collect();
    // a setup of ours that is on (of its turns the likeliest)
    if let Some(on) = c.pack.on(s, x) {
        let theirs = c.pack.on(s, 1 - x).map_or(0.0, |on| c.pack.win(on).net);
        let turn = c.pack.turns(on).into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).map(|t| t.1);
        for w in list.iter_mut().filter(|w| turn.is_some_and(|t| (w.go, w.attack) == (go_of(&t), attack_of(&t)))) {
            let ([ours, theirs], played) = first([c.pack.win(on).net, theirs], [w.ours, w.theirs], o.mean_now(e, s, x));
            if played == First::Ours {
                (w.ours, w.theirs, w.start) = (ours, theirs, turn);
            }
        }
    }
    settle(&mut list);
    Some(Turn { mode, list, replies })
}

/// The turn a way means: a setup's own; else the move with its weapon, the gun aimed where it hits likeliest by how the other moves.
pub fn played(o: &OnePass, e: &Engine, s: &State, x: usize, w: &Weighed, replies: &[(usize, f32)]) -> RawTurn {
    if let Some(t) = w.start {
        return t;
    }
    let (c, mut t) = (o.c, turn_of(w.go));
    let Some(attack) = w.attack else { return t };
    let [gun, push, _] = weapons(e);
    let at = |p: P| AttackIn::Named { attack: attack as u8, target: TargetIn::Tile(p) };
    if attack == push {
        // (it needs no aim)
        return w.gives.map_or(RawTurn { attack: AttackIn::Named { attack: attack as u8, target: TargetIn::Missing }, ..t }, |g| g.1);
    }
    t.attack = if attack == gun {
        let from = c.landing(w.go, s.fighters[x].pos);
        let target = c.target(e, s, 1 - x, crate::shots::FLIGHT);
        let odds = c.odds_from(e, s, 1 - x, c.m.place(c.m.tile_at(s.fighters[x].pos)), &target);
        let aims = c.aims(e, attack, from, &target);
        let risk = aims.iter().map(|a| (a.0, c.risk(&target, &a.1, &odds, Some(replies), crate::crossing::onepass::SEEN)));
        match risk.max_by(|a, b| a.1.total_cmp(&b.1)) {
            Some((p, _)) => at(p),
            None => return t,
        }
    } else {
        w.aim.map_or(AttackIn::None, at)
    };
    t
}

/// The attack of a turn, its place in the rules.
pub fn attack_of(t: &RawTurn) -> Option<usize> {
    if let AttackIn::Named { attack, .. } = t.attack { Some(attack as usize) } else { None }
}
