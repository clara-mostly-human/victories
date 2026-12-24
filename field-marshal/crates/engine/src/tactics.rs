//! A turn by the three layers: what the tactics find for each way to play it, a move with one of our weapons or none (`crossing::onepass`:
//! setups, pads and shots, ours and theirs), what the exact solver of the next ticks says it gives up, and the strategy's nudge
//! (`modes`). The way with the most is played. Everything each layer said is kept (`Weighed`), so that a bad move can be
//! traced to the layer that made it.

use crate::crossing::onepass::{first, First, OnePass};
use crate::habits::{self, Part};
use crate::geom::P;
use crate::modes::Mode;
use crate::movemap::facts::Facts;
use crate::movemap::{turn_of, GOS};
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
    /// what it gives up against the one best mix of theirs the solver found
    pub mixed: f32,
    /// how much worse the solver says it is where we may not dash in the ticks after it, and how much better where they may not dash at all: what a dash has to save
    pub saves: [f32; 2],
    pub nudge: f32,
    /// what positions like those it leads to brought in real games (`patterns`), where they are looked at
    pub like: f32,
    /// what the search turn after turn makes of it with the patterns as its judge (`Layers::further`), in points of a hundred games won, where it is asked
    pub further: f32,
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

/// What a hp that a move gives up by the exact solver costs really: 0.7 in this bot's own games on columns (111 turns that gave up 2 and more, against today's bot),
/// 0.4 (+-0.1) in songbird's games and 0.3 in today's bot's against itself, held against moves that give up nothing in positions of the same worth.
const MARK: f32 = 0.7;

/// How much each part of a way counts.
#[derive(Clone, Copy, Debug)]
pub struct Shares {
    /// of the look many ticks ahead
    pub ahead: f32,
    /// of what the exact solver says it gives up
    pub mark: f32,
    /// of what positions like those it leads to brought in real games
    pub like: f32,
    /// of what the search turn after turn says
    pub further: f32,
    /// hp at most for a dash of ours that alone can save us after it, and for one of theirs that has to save them
    pub dash: [f32; 2],
}

impl Default for Shares {
    fn default() -> Shares {
        Shares { ahead: 1.0, mark: MARK, like: 0.0, further: 0.0, dash: [0.0; 2] }
    }
}

/// Puts the parts together and the best first. The look many ticks ahead goes by how the other really moves; the exact solver knows the one answer that punishes a
/// way most.
pub fn settle(list: &mut [Weighed], shares: &Shares) {
    // (a way the solver had no time to finish counts as giving up what the worst finished one does: it must not come out on
    // top because nobody looked)
    let worst = list.iter().filter_map(|w| w.gives.filter(|g| g.2)).map(|g| g.0).reduce(f32::max);
    for w in list.iter_mut() {
        let gives = match (&w.gives, worst) {
            (Some((hp, _, true)), _) => *hp,
            (g, Some(worst)) => g.map_or(worst, |g| g.0.max(worst)),
            (_, None) => 0.0,
        };
        w.tactics = shares.ahead * w.deep() + shares.like * w.like + shares.further * w.further - shares.mark * gives - w.saves[0].min(shares.dash[0]) + w.saves[1].min(shares.dash[1]);
    }
    list.sort_by(|a, b| b.total().total_cmp(&a.total()).then((a.attack, a.go).cmp(&(b.attack, b.go))));
}

/// A turn worked out: the ways to play it, the best first.
pub struct Turn {
    pub mode: Mode,
    pub list: Vec<Weighed>,
    /// how likely each move of the other's is this turn
    pub replies: Vec<(usize, f32)>,
    /// the same of ours, as the other sees us
    pub habit: Vec<(usize, f32)>,
}

/// The odds of fighter `i`'s moves of this very turn. `all`: the weights of `Part::All`.
pub fn by_habit(o: &OnePass, e: &Engine, s: &State, i: usize, all: &[f32]) -> Vec<(usize, f32)> {
    let moves = habits::marks(o.c.facts, e, s, i, s.fighters[1 - i].pos, Part::All);
    moves.iter().map(|m| m.0).zip(habits::odds(all, &moves)).collect()
}

/// Fighter `x` of `s`, the other in sight or taken to be where `s` has it. `all`: the weights of `Part::All` for the
/// other's move of this very turn. None: one of the two is dead.
pub fn turn(o: &OnePass, e: &Engine, s: &State, x: usize, all: &[f32], threads: usize) -> Option<Turn> {
    if s.result.is_some() || s.fighters.iter().any(|f| !f.alive) {
        return None;
    }
    let c = o.c;
    let replies = by_habit(o, e, s, 1 - x, all);
    let mode = Mode::of(c.facts, e, s, x, o.walk);
    let mut nudges = mode.nudges(c.facts, e, s, x, o.walk);
    if mode == Mode::Press && s.fighters[x].cd_dash > 0 {
        nudges.iter_mut().for_each(|n| *n *= o.press);
    }
    if let Some(heals) = &o.heals {
        // (what the played games say of a pad that comes back later, in place of the plain nudge toward it)
        if matches!(mode, Mode::Heal(k) if Facts::pad_clock(s, k) > o.deep) {
            nudges = [0.0; GOS];
        }
        nudges.iter_mut().zip(heals.nudges(c.facts, e, s, x, o.deep)).for_each(|(n, h)| *n += h);
    }
    let habit = by_habit(o, e, s, x, all);
    let ways = o.ways(e, s, x, &replies, &habit, threads);
    let mut list: Vec<Weighed> = ways.into_iter().map(|w| Weighed { go: w.go, attack: w.attack, aim: w.aim, start: None, ours: w.ours, theirs: w.theirs, gives: None, mixed: 0.0, saves: [0.0; 2], nudge: nudges[w.go], like: 0.0, further: 0.0, tactics: 0.0 }).collect();
    let theirs = c.pack.on(s, 1 - x).map_or(0.0, |on| c.pack.win(on).net);
    // (a setup doesn't stop the zone)
    let place = c.m.place(c.m.tile_at(s.fighters[x].pos));
    let out = o.ring.as_ref().map_or_else(|| c.zone_out(e, s, x, 0).get(place).copied().unwrap_or(0.0), |r| r.held(s.tick, place));
    // a setup of ours that is on (of its turns the likeliest)
    let mut ours_now = None;
    if let Some(on) = c.pack.on(s, x) {
        let turn = c.pack.turns(on).into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).map(|t| t.1);
        for w in list.iter_mut().filter(|w| turn.is_some_and(|t| (w.go, w.attack) == (go_of(&t), attack_of(&t)))) {
            let ([ours, theirs], played) = first([c.pack.win(on).net, theirs], [w.ours, w.theirs - out], o.mean_now(e, s, x), &o.paid, o.started_now(e, s, x));
            if played == First::Ours {
                (w.ours, w.theirs, w.start) = (ours, theirs + out, turn);
                ours_now = turn;
            }
        }
    }
    // one of theirs that is on, and nothing of ours to come first: what the tables pay for it, with the rest by our move
    if theirs > 0.0 && ours_now.is_none() && o.played {
        for w in &mut list {
            let [ours, theirs] = first([0.0, theirs], [w.ours, w.theirs - out], o.mean_now(e, s, x), &o.paid, o.started_now(e, s, x)).0;
            (w.ours, w.theirs) = (ours, theirs + out);
        }
    }
    settle(&mut list, &Shares::default());
    Some(Turn { mode, list, replies, habit })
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
    t.attack = if attack == gun && w.aim.is_none() {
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
