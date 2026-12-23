//! What the movement map knows about a position, for whoever chooses a move. Facts only: nothing here
//! says what is worth more than what.
//!
//! Three questions are asked in the same form, each with a clock:
//! - a pad, by the turns until something is on it: who is surely the first to take it,
//! - the other's push, by its wait: do we surely stay out of a wall push for good and in the zone, or can
//!   it force us into one or out of it,
//! - getting away, by turns: are we surely out of the other's sight and shots once within so many turns.
//!
//! Each is answered for the position as it is ([`Stand`]) and for each of our moves ([`Replies`]): how many
//! replies the other has, after how many of them it is sure for us and after how many it is lost. "Sure"
//! always means whatever the other does with its feet. A fighter that is slowed, stunned or in a blast to come
//! moves as it really can.
//!
//! Beside them: which moves leave a way out of what is in the air ([`Facts::air`]), from where a shot hits a
//! tile with no way out ([`Facts::hit_from`]), where a fighter can be in a few turns ([`Facts::reach`]),
//! which tiles the other can neither see nor shoot at in the next turns ([`Facts::dark`]), and how many
//! turns it takes from any tile to any other ([`Facts::turns_to`]).
//!
//! The sets are large but say the same in most places, so equal ones are kept once ([`Small`]).

use super::dangers::{Dodge, Threat};
use super::{bit, flip, flip_go, kind, parallel, position, put, turn_of, wait_of, Board, Layer, Mirror, MoveMap, Wait, EMPTY, GOS, WORDS};
use crate::events::Event;
use crate::geom::{DIR_VEC, chebyshev, P};
use crate::observe::can_see;
use crate::pvsearch::KeyHasher;
use crate::rules::AttackKind;
use crate::state::{Area, FState, State, EMPTY_AREA, NO_BUFF};
use crate::stayout::{forced, lands, stays};
use crate::step::zone_radius_at;
use crate::Engine;
use std::collections::HashMap;
use std::hash::BuildHasherDefault;
use std::sync::{Mutex, OnceLock};

/// From how many turns before a pad fills the race for it is looked at.
pub const PAD_TURNS: usize = 24;
/// For how many turns the ways out of sight are worked out.
pub const AWAY_TURNS: usize = 4;
/// For how many turns `reach` is kept.
pub const REACH_TURNS: usize = 4;
/// Who stays in the zone stays in the one there will be in so many turns, where it is in that already: about as long as
/// it takes to walk from one ring of it into the next.
const ZONE_AHEAD: i32 = 24;

/// A tile and a wait of a fighter, as the map numbers them.
pub type At = (u16, usize);

/// How a side stands to something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stand {
    /// it is ours whatever the other does
    Sure,
    Open,
    /// the other can make sure that it is not
    Lost,
}

/// What the other's replies make of one of our moves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Replies {
    /// the moves the other has
    pub all: u8,
    /// after so many of them we are sure
    pub sure: u8,
    /// after so many of them it is lost
    pub lost: u8,
}

impl Replies {
    pub fn stand(&self) -> Stand {
        if self.sure == self.all {
            Stand::Sure
        } else if self.lost == self.all {
            Stand::Lost
        } else {
            Stand::Open
        }
    }
}

/// By our move, what it leads to. None: we may not make it.
pub type Moves = [Option<Replies>; GOS];

/// One bit for each pair of waits.
type Pairs = [u64; 8];

/// Sets of positions, those pairs of waits that are the same for two placements or in two sets kept once.
#[derive(Default)]
struct Small {
    pairs: Vec<Pairs>,
    known: HashMap<Pairs, u32>,
    /// by set, then by home tile and the other's tile: which of `pairs`
    sets: Vec<Vec<u32>>,
}

impl Small {
    /// Adds a set; its place among the sets.
    fn add(&mut self, m: &MoveMap, l: &Layer) -> usize {
        let n = m.waits.len();
        assert!(n * n <= 512, "too many waits");
        let rows: Vec<Vec<Pairs>> = parallel(m.homes.len(), |hi| {
            let boards = &l.boards[m.at(m.homes[hi], 0, 0)..][..n * n];
            let mut out = vec![[0; 8]; m.tiles.len()];
            for (k, b) in boards.iter().enumerate() {
                for (p, t) in out.iter_mut().zip(&m.tiles) {
                    p[k >> 6] |= (bit(b, *t as usize) as u64) << (k & 63);
                }
            }
            out
        });
        let set: Vec<u32> = rows.into_iter().flatten().map(|p| {
            *self.known.entry(p).or_insert_with(|| {
                self.pairs.push(p);
                self.pairs.len() as u32 - 1
            })
        }).collect();
        self.sets.iter().position(|s| *s == set).unwrap_or_else(|| {
            self.sets.push(set);
            self.sets.len() - 1
        })
    }

    #[inline]
    fn has(&self, m: &MoveMap, set: usize, (a, wa): At, (b, wb): At) -> bool {
        let (home, mi) = m.home_of[m.place[a as usize] as usize];
        let hi = m.home_nr[home as usize] as usize;
        let b = m.place[flip(m.w, m.h, b as usize, mi)] as usize;
        let k = wa * m.waits.len() + wb;
        self.pairs[self.sets[set][hi * m.tiles.len() + b] as usize][k >> 6] >> (k & 63) & 1 != 0
    }

    fn bytes(&self) -> usize {
        self.pairs.len() * 64 + self.sets.iter().map(|s| s.len() * 4).sum::<usize>()
    }
}

/// Who takes a pad with something on it in a turn: by one of our homes, our go and theirs, the tiles of theirs from
/// which we do and from which they do.
struct Taken {
    which: Vec<u16>,
    boards: Vec<[Board; 2]>,
}

impl Taken {
    fn new(e: &Engine, m: &MoveMap, pi: usize) -> Taken {
        let ready = Wait { step: 0, dash: 0, held: 0 };
        let mut events = Vec::new();
        let mut who = |a: u16, b: u16, ga: usize, gb: usize| {
            let mut s = position(e, [m.tile(a), m.tile(b)], [ready, ready]);
            (s.pads[pi].available, s.pads[pi].respawn_tick) = (true, 0);
            e.step_events(&mut s, &[turn_of(ga), turn_of(gb)], &mut events);
            events.iter().find_map(|x| match x {
                Event::Pickup { fighter, pad, .. } if *pad as usize == pi + 1 => Some(*fighter as usize),
                _ => None,
            })
        };
        // with nobody in the way: does this go take it?
        let far = |a: u16| *m.tiles.iter().max_by_key(|b| chebyshev(m.tile(a), m.tile(**b))).unwrap();
        let alone: Vec<[bool; GOS]> = m.tiles.iter().map(|a| std::array::from_fn(|g| m.solo[m.place[*a as usize] as usize][g].is_some() && who(*a, far(*a), g, 0) == Some(1))).collect();
        let takes = |t: u16, g: usize| alone[m.place[t as usize] as usize][g];
        let (mut which, mut boards, mut known) = (Vec::new(), Vec::new(), HashMap::new());
        for (hi, &a) in m.homes.iter().enumerate() {
            for ga in 0..GOS {
                for gb in 0..GOS {
                    let clashes = &m.clashes[(hi * GOS + ga) * GOS + gb];
                    let mut l = [EMPTY; 2];
                    for &b in m.tiles.iter().filter(|b| **b != a) {
                        // both of them, or one that is stopped by the other: the engine says
                        let first = match (takes(a, ga), takes(b, gb)) {
                            (false, false) => None,
                            (true, false) if !clashes.iter().any(|c| c.b == b) => Some(1),
                            (false, true) if !clashes.iter().any(|c| c.b == b) => Some(2),
                            _ if m.solo[m.place[a as usize] as usize][ga].is_none() || m.solo[m.place[b as usize] as usize][gb].is_none() => None,
                            _ => who(a, b, ga, gb),
                        };
                        if let Some(f) = first {
                            put(&mut l[f - 1], b as usize, true);
                        }
                    }
                    which.push(*known.entry(l).or_insert_with(|| {
                        boards.push(l);
                        boards.len() as u16 - 1
                    }));
                }
            }
        }
        Taken { which, boards }
    }

    fn at(&self, hi: usize, ga: usize, gb: usize) -> &[Board; 2] {
        &self.boards[self.which[(hi * GOS + ga) * GOS + gb] as usize]
    }
}

/// What can decide a question as a turn ends.
enum Kind {
    /// the pad was taken in it
    Pad(Taken),
    /// a push in it lands, or we leave the zone: the sets where neither does us lasting harm, and where it drives us into a
    /// wall or we are out (it first), for a turn with the push ready and for any other
    Push([[usize; 2]; 2]),
    /// the turn ends out of sight: the set of that
    Away(usize),
}

/// One question about a position with a clock that runs down by one each turn.
struct Family {
    m: MoveMap,
    small: Small,
    /// by the clock before a turn: the set we are sure in, and the one the other is (it first)
    now: Vec<[usize; 2]>,
    /// by the clock before a turn: the sets the turn has to end in for that
    then: Vec<[usize; 2]>,
    kind: Kind,
}

impl Family {
    fn ask(&self, sets: &[usize; 2], us: At, them: At) -> Stand {
        if self.small.has(&self.m, sets[0], us, them) {
            Stand::Sure
        } else if self.small.has(&self.m, sets[1], them, us) {
            Stand::Lost
        } else {
            Stand::Open
        }
    }

    fn stand(&self, clock: usize, us: At, them: At) -> Stand {
        self.ask(&self.now[clock.min(self.now.len() - 1)], us, them)
    }

    /// Who takes the pad, if this is about one: in a turn that starts with something on it.
    fn taken(&self, clock: usize, (a, ga): (u16, usize), (b, gb): (u16, usize)) -> Option<Stand> {
        let Kind::Pad(t) = &self.kind else { return None };
        if clock > 0 {
            return None;
        }
        let m = &self.m;
        let (home, mi) = m.home_of[m.place[a as usize] as usize];
        let b = flip(m.w, m.h, b as usize, mi);
        let [ours, theirs] = t.at(m.home_nr[home as usize] as usize, flip_go(ga, mi), flip_go(gb, mi));
        if bit(ours, b) {
            Some(Stand::Sure)
        } else {
            bit(theirs, b).then_some(Stand::Lost)
        }
    }
}

/// A fighter as it really is: its tile and waits, also ones the map does not have.
type Foot = (u16, Wait);

/// One question asked of a position in which a fighter is slowed, stunned or in a blast to come: played out turn by
/// turn until both are on the map again.
struct Look<'a> {
    f: &'a Family,
    d: &'a Dodge<'static>,
    clock: usize,
    /// by fighter, then by turn from this one on: the tiles a step from which is slowed
    slows: [Vec<Board>; 2],
    /// for a fighter that is not in the zone to come yet: how many turns it takes there, by floor tile and wait, and how many
    /// there are, this one with them
    walk: Option<(&'a [u8], usize)>,
    known: HashMap<u64, bool, BuildHasherDefault<KeyHasher>>,
    /// by turn and by who is asked for: the answer that last spoilt it, tried first the next time
    spoils: HashMap<(usize, bool), usize>,
}

impl Look<'_> {
    fn on_map(&self, turn: usize, who: usize, (t, w): Foot) -> Option<At> {
        let slowed = self.slows[who].get(turn).is_some_and(|b| bit(b, t as usize));
        Some((t, self.f.m.waits.iter().position(|x| *x == w).filter(|_| !slowed)?))
    }

    /// What a fighter can do with its feet in this turn, and its waits after it.
    fn goes(&self, turn: usize, who: usize, (t, w): Foot) -> impl Iterator<Item = (usize, Wait)> + '_ {
        let slowed = self.slows[who].get(turn).is_some_and(|b| bit(b, t as usize));
        let solo = &self.f.m.solo[self.f.m.place[t as usize] as usize];
        (0..GOS).filter(|g| solo[*g].is_some()).filter_map(move |g| {
            let (step, dash, held) = self.d.waited((w.step, w.dash, w.held), kind(g), slowed)?;
            Some((g, Wait { step, dash, held }))
        })
    }

    /// Is a turn that ends so sure for us (`ours`), or lost? `still`: the other could do nothing in it.
    fn end(&mut self, turn: usize, ours: bool, us: (Foot, usize), them: (Foot, usize), still: bool) -> bool {
        let f = self.f;
        let mut clock = self.clock.saturating_sub(turn);
        if still && matches!(f.kind, Kind::Push(_)) {
            clock = clock.max(1);
        }
        if let Some(who) = f.taken(clock, (us.0 .0, us.1), (them.0 .0, them.1)) {
            return who == if ours { Stand::Sure } else { Stand::Lost };
        }
        let (a, b) = f.m.after(us.0 .0, them.0 .0, us.1, them.1);
        let (us, them) = ((a, us.0 .1), (b, them.0 .1));
        if let Some((turns, left)) = self.walk {
            // (slowed or stunned it takes that much longer)
            let w = us.1;
            let (late, wait) = (w.held.max(w.step - 1).max(0), f.m.wait(w.step.clamp(0, 1), w.dash).unwrap_or(0));
            let way = turns[f.m.place[a as usize] as usize * f.m.waits.len() + wait] as usize;
            if way > 0 && way + late as usize > left.saturating_sub(turn + 1) {
                return !ours;
            }
        }
        let sets = &f.then[clock.min(f.then.len() - 1)];
        let on = [self.on_map(turn + 1, 0, us), self.on_map(turn + 1, 1, them)];
        if on != [None; 2] {
            // one that is slowed or stunned is never better off for it: often that settles it
            let (x, y) = (on[0].unwrap_or((us.0, near(&f.m, us.1))), on[1].unwrap_or((them.0, near(&f.m, them.1))));
            let is = if ours { f.small.has(&f.m, sets[0], x, y) } else { f.small.has(&f.m, sets[1], y, x) };
            if (on[0].is_some() || is != ours) && (on[1].is_some() || is == ours) {
                return is;
            }
        }
        // (slowed or stunned it is taken here as if it were not: these sets ask for the tiles and for a dash just made)
        let (x, y) = ((us.0, near(&f.m, us.1)), (them.0, near(&f.m, them.1)));
        match f.kind {
            Kind::Push(sets) => {
                let [harmless, slam] = sets[clock.min(1)];
                if ours && !f.small.has(&f.m, harmless, x, y) {
                    return false;
                }
                if !ours && f.small.has(&f.m, slam, y, x) {
                    return true;
                }
            }
            Kind::Away(gone) => {
                let away = f.small.has(&f.m, gone, x, y);
                if away || clock <= 1 {
                    return away == ours;
                }
            }
            _ => {}
        }
        self.start(turn + 1, ours, us, them)
    }

    /// The same as a turn begins.
    fn start(&mut self, turn: usize, ours: bool, us: Foot, them: Foot) -> bool {
        let key = [us, them].iter().fold((turn * 2 + ours as usize) as u64, |k, (t, w)| [w.step, w.dash, w.held].iter().fold(k << 9 | *t as u64, |k, x| k << 5 | *x as u64));
        if let Some(x) = self.known.get(&key) {
            return *x;
        }
        let a: Vec<_> = self.goes(turn, 0, us).collect();
        let b: Vec<_> = self.goes(turn, 1, them).collect();
        let (mine, answers) = if ours { (&a, &b) } else { (&b, &a) };
        let mut first = self.spoils.get(&(turn, ours)).copied().unwrap_or(0);
        let mut x = false;
        for m in mine {
            let mut spoilt = false;
            let then = |g: usize| answers.iter().filter(move |r| r.0 == g).chain(answers.iter().filter(move |r| r.0 != g));
            for r in then(first) {
                let ((ga, wa), (gb, wb)) = if ours { (*m, *r) } else { (*r, *m) };
                if !self.end(turn, ours, ((us.0, wa), ga), ((them.0, wb), gb), them.1.held > 0) {
                    (first, spoilt) = (r.0, true);
                    break;
                }
            }
            if !spoilt {
                x = true;
                break;
            }
        }
        self.spoils.insert((turn, ours), first);
        self.known.insert(key, x);
        x
    }

    fn stand(&mut self, us: Foot, them: Foot) -> Stand {
        // (a blast near by: a turn is looked ahead at least)
        if let (Some(a), Some(b), true) = (self.on_map(0, 0, us), self.on_map(0, 1, them), self.slows.iter().all(Vec::is_empty) && self.walk.is_none()) {
            return self.f.stand(self.clock, a, b);
        }
        if self.start(0, true, us, them) {
            Stand::Sure
        } else if self.start(0, false, us, them) {
            Stand::Lost
        } else {
            Stand::Open
        }
    }

    fn moves(&mut self, us: Foot, them: Foot) -> Moves {
        let mut out = [None; GOS];
        let theirs: Vec<_> = self.goes(0, 1, them).collect();
        for (ga, wa) in self.goes(0, 0, us).collect::<Vec<_>>() {
            let mut n = Replies { all: theirs.len() as u8, ..Replies::default() };
            for (gb, wb) in &theirs {
                let (a, b) = (((us.0, wa), ga), ((them.0, *wb), *gb));
                if self.end(0, true, a, b, them.1.held > 0) {
                    n.sure += 1;
                } else if self.end(0, false, a, b, them.1.held > 0) {
                    n.lost += 1;
                }
            }
            out[ga] = Some(n);
        }
        out
    }
}

/// The wait on the map that comes nearest to one that need not be on it: a slowed step counts as a step just made.
fn near(m: &MoveMap, w: Wait) -> usize {
    let same = m.waits.iter().position(|x| *x == w);
    same.or_else(|| m.wait(w.step.clamp(0, 1), w.dash)).or_else(|| m.wait(0, w.dash)).unwrap_or(0)
}

/// A shot or blast in the air, and what our moves make of it.
#[derive(Clone, Debug)]
pub struct Air {
    /// hp a hit takes, the power-up counted
    pub hp: i32,
    /// by move: is there a way out of it after it, slowed by every blast there is; None: we may not make it
    pub out: [Option<bool>; GOS],
}

pub struct Facts {
    pub m: &'static MoveMap,
    dodge: Dodge<'static>,
    /// which attack the push is, and by how far the zone reaches, the widest first, who stays out of it
    push: Option<(usize, Vec<(i32, Family)>)>,
    /// by the same zones, how many turns it takes into each, by floor tile and wait
    walks: Vec<Vec<u8>>,
    /// the races, and by pad: which one, and the mirror that takes the pad there
    races: Vec<Family>,
    pads: Vec<(usize, Mirror)>,
    away: Option<Family>,
    /// by floor tile and wait of the one who is hit
    hit_from: Vec<Board>,
    /// by the shooter's floor tile and the wait of the one who is hit
    hit_to: Vec<Board>,
    /// by floor tile: what is seen from there
    sees: Vec<Board>,
    /// by turns, then floor tile and wait
    reach: Vec<Vec<Board>>,
    /// by floor tile and wait, then the tile to get to
    turns: Vec<u8>,
    /// the steps from one floor tile to another, and the turns from one step to the next
    steps: Vec<u8>,
    pace: i32,
}

impl Facts {
    fn new(e: &Engine) -> Facts {
        let e: &'static Engine = Box::leak(Box::new(e.clone()));
        let m: &'static MoveMap = Box::leak(Box::new(MoveMap::new(e, |_| true)));
        let dodge = Dodge::without_aims(e, m);
        let sees: Vec<Board> = parallel(m.tiles.len(), |i| dodge.seen_from(m.tile(m.tiles[i])));
        let hit_to = dodge.blind_hits(&sees);
        let hit_from = turned(m, &hit_to);
        let (races, pads) = races(e, m);
        let (reach, turns) = reach(m);
        let push = push(e, m);
        let inside = |r: i32| -> Vec<usize> { (0..m.tiles.len()).filter(|t| chebyshev(m.tile(m.tiles[*t]), e.map.center) <= r).collect() };
        let walk = |r: i32| -> Vec<u8> { turns.chunks(m.tiles.len()).map(|to| inside(r).iter().map(|t| to[*t]).min().unwrap_or(u8::MAX)).collect() };
        let walks = push.iter().flat_map(|p| &p.1).map(|z| walk(z.0)).collect();
        Facts { m, push, walks, races, pads, away: Some(away(e, m, &hit_from)), dodge, hit_from, hit_to, sees, reach, turns, steps: steps(e, m), pace: e.rules.move_cooldown }
    }

    /// Only what `reach`, `turns_to`, `hit_from`, `dark` and `at` need, in a fraction of the time and the memory: no pads, wall
    /// pushes and getting away.
    pub fn of_feet(e: &Engine) -> Facts {
        let e: &'static Engine = Box::leak(Box::new(e.clone()));
        let m: &'static MoveMap = Box::leak(Box::new(MoveMap::new(e, |_| true)));
        let dodge = Dodge::without_aims(e, m);
        let sees: Vec<Board> = parallel(m.tiles.len(), |i| dodge.seen_from(m.tile(m.tiles[i])));
        let hit_to = dodge.blind_hits(&sees);
        let hit_from = turned(m, &hit_to);
        let (reach, turns) = reach(m);
        Facts { m, push: None, walks: Vec::new(), races: Vec::new(), pads: Vec::new(), away: None, dodge, hit_from, hit_to, sees, reach, turns, steps: steps(e, m), pace: e.rules.move_cooldown }
    }

    /// The ones for this engine's map and rules, worked out once (some seconds) and kept.
    pub fn of(e: &Engine) -> &'static Facts {
        Facts::slot(e).get_or_init(|| Facts::new(e))
    }

    /// The same if they are there already: a bot does not wait for them in a match.
    pub fn ready(e: &Engine) -> Option<&'static Facts> {
        Facts::slot(e).get()
    }

    fn slot(e: &Engine) -> &'static OnceLock<Facts> {
        static ALL: OnceLock<Mutex<HashMap<(String, String), &'static OnceLock<Facts>>>> = OnceLock::new();
        let mut all = ALL.get_or_init(Default::default).lock().unwrap_or_else(|p| p.into_inner());
        *all.entry((e.map.name.clone(), e.rules.hash.clone())).or_insert_with(|| Box::leak(Box::default()))
    }

    /// Where fighter `i` is on the map before the turn of `s`. None: its waits are not on the map, it is slowed or stunned.
    pub fn at(&self, s: &State, i: usize) -> Option<At> {
        let w = wait_of(s, i);
        Some((self.m.tile_at(s.fighters[i].pos), self.m.waits.iter().position(|x| *x == w)?))
    }

    /// A question asked for fighter `i` of `s`, the map turned by `mi` first.
    fn look<'a>(&'a self, f: &'a Family, clock: usize, s: &State, i: usize, mi: Mirror) -> (Look<'a>, Foot, Foot) {
        let m = self.m;
        let foot = |x: usize| -> Foot { (flip(m.w, m.h, m.tile_at(s.fighters[x].pos) as usize, mi) as u16, wait_of(s, x)) };
        let slows = |x: usize| self.dodge.slowing(s, x).slows.iter().map(|b| m.flipped(b, mi)).collect();
        (Look { f, d: &self.dodge, clock, slows: [slows(i), slows(1 - i)], walk: None, known: HashMap::default(), spoils: HashMap::new() }, foot(i), foot(1 - i))
    }

    // ---------------------------------------------------------------- pads

    /// By turn from this one on: the tiles a step from which is slowed for fighter `i`, by the other's frosts on the board.
    pub fn slows(&self, s: &State, i: usize) -> Vec<Board> {
        self.dodge.slowing(s, i).slows
    }

    /// The turns until something is on pad `pad`, in the turn of `s`: 0, it is there.
    pub fn pad_clock(s: &State, pad: usize) -> usize {
        if s.pads[pad].available { 0 } else { (s.pads[pad].respawn_tick - s.tick).max(0) as usize }
    }

    /// Who is surely first at pad `pad`: fighter `i` of `s` (sure) or the other (lost). None: it fills in more than
    /// `PAD_TURNS` turns. (Whether the pad is in the zone is not looked at.)
    pub fn pad(&self, s: &State, i: usize, pad: usize) -> Option<Stand> {
        let (mut l, us, them) = self.pad_look(s, i, pad)?;
        Some(l.stand(us, them))
    }

    /// The same after each of our moves. Sure: we have taken it or are sure to be first.
    pub fn pad_moves(&self, s: &State, i: usize, pad: usize) -> Option<Moves> {
        let (mut l, us, them) = self.pad_look(s, i, pad)?;
        let turned = l.moves(us, them);
        Some(std::array::from_fn(|g| turned[flip_go(g, self.pads[pad].1)]))
    }

    fn pad_look(&self, s: &State, i: usize, pad: usize) -> Option<(Look<'_>, Foot, Foot)> {
        let (k, mi) = self.pads[pad];
        let clock = Facts::pad_clock(s, pad);
        (clock <= PAD_TURNS).then(|| self.look(&self.races[k], clock, s, i, mi))
    }

    /// As `pad`, for two fighters on the map and so many turns until something is on it.
    pub fn pad_at(&self, pad: usize, clock: usize, us: At, them: At) -> Option<Stand> {
        let ((k, mi), m) = (self.pads[pad], self.m);
        let f = |(t, w): At| (flip(m.w, m.h, t as usize, mi) as u16, w);
        (clock <= PAD_TURNS).then(|| self.races[k].stand(clock, f(us), f(them)))
    }

    // ---------------------------------------------------------------- the other's push

    /// Does fighter `i` of `s` surely stay out of the other's wall pushes, and in the zone, for as long as the zone is as it is
    /// looked at? Lost: the other can force it into a wall or out of the zone. The zone looked at is the one there will be in
    /// `ZONE_AHEAD` turns for a fighter that is in that; else the one there is, with time left to walk into the
    /// next, the other standing in the way not reckoned with (and what was sure in the one may not be in the next); outside that too it is left out. None: there is no push.
    pub fn push(&self, e: &Engine, s: &State, i: usize) -> Option<Stand> {
        let (mut l, us, them) = self.push_look(e, s, i)?;
        Some(l.stand(us, them))
    }

    /// The same after each of our moves; a push made in this very turn is in it.
    pub fn push_moves(&self, e: &Engine, s: &State, i: usize) -> Option<Moves> {
        let (mut l, us, them) = self.push_look(e, s, i)?;
        Some(l.moves(us, them))
    }

    /// The same if the other may also throw its frost in this turn, on the tile the move leads to: sure or lost whichever of
    /// push, frost and nothing it chooses. As `push_moves` while its frost is not ready. (Some thousandths of a second
    /// where the two are near each other: once a turn, not for every place of a search.)
    pub fn push_moves_in_frost(&self, e: &Engine, s: &State, i: usize) -> Option<Moves> {
        let (m, o) = (self.m, &s.fighters[1 - i]);
        let frost = e.rules.attacks.iter().zip(&o.cd_attack).find_map(|(a, cd)| match a.kind {
            AttackKind::Area { range, fuse, radius, .. } if *cd <= 0 && o.state == FState::Idle => Some((range, fuse, radius)),
            _ => None,
        });
        let Some((range, fuse, radius)) = frost else { return self.push_moves(e, s, i) };
        let (mut plain, us, them) = self.push_look(e, s, i)?;
        let theirs: Vec<_> = plain.goes(0, 1, them).collect();
        let mut thrown: HashMap<u16, Look> = HashMap::new();
        let mut out = [None; GOS];
        for (ga, wa) in plain.goes(0, 0, us).collect::<Vec<_>>() {
            let mut n = Replies { all: theirs.len() as u8, ..Replies::default() };
            for (gb, wb) in &theirs {
                let (at, from) = m.after(us.0, them.0, ga, *gb);
                let (a, b) = (((us.0, wa), ga), ((them.0, *wb), *gb));
                let mut sure = plain.end(0, true, a, b, them.1.held > 0);
                let mut lost = !sure && plain.end(0, false, a, b, them.1.held > 0);
                let (p, q) = (m.tile(from), m.tile(at));
                if p != q && chebyshev(p, q) <= range.min(e.rules.sight_radius) && e.map.has_line_of_sight(p, q) {
                    let l = thrown.entry(at).or_insert_with(|| {
                        let mut l = self.push_look(e, s, i).unwrap().0;
                        // (it slows from the next turn on)
                        let blast = Area { pos: q, launched_tick: s.tick, explodes_tick: s.tick + fuse, radius, ..EMPTY_AREA };
                        let slows = &mut l.slows[0];
                        for (k, b) in self.dodge.blast(&blast, s.tick + 1).slows.iter().enumerate() {
                            slows.resize(slows.len().max(k + 2), EMPTY);
                            slows[k + 1] = std::array::from_fn(|x| slows[k + 1][x] | b[x]);
                        }
                        l
                    });
                    // (it throws in place of the push)
                    let still = l.end(0, true, a, b, true);
                    lost |= !still && l.end(0, false, a, b, true);
                    sure &= still;
                }
                (n.sure, n.lost) = (n.sure + sure as u8, n.lost + lost as u8);
            }
            out[ga] = Some(n);
        }
        Some(out)
    }

    fn push_look(&self, e: &Engine, s: &State, i: usize) -> Option<(Look<'_>, Foot, Foot)> {
        let (burst, zones) = self.push.as_ref()?;
        let out = chebyshev(s.fighters[i].pos, e.map.center);
        let to_come = zone_radius_at(&e.rules, &e.map, s.tick + ZONE_AHEAD);
        let of = |r: i32| zones.iter().position(|z| z.0 <= r).unwrap_or(zones.len() - 1);
        let k = [to_come, s.zone_radius].iter().find(|r| out <= **r).map_or(0, |r| of(*r));
        let mut look = self.look(&zones[k].1, s.fighters[1 - i].cd_attack[*burst].max(0) as usize, s, i, self.m.mirrors[0]);
        if to_come < out && out <= s.zone_radius {
            // (in it as the turn ends in which it closes)
            let next = (s.tick..).find(|t| zone_radius_at(&e.rules, &e.map, *t) < s.zone_radius).unwrap();
            look.0.walk = Some((&self.walks[of(zone_radius_at(&e.rules, &e.map, next))], (next + 1 - s.tick) as usize));
        }
        Some(look)
    }

    // ---------------------------------------------------------------- out of sight

    /// Can fighter `i` of `s` make sure that, at the end of one of the next `turns` turns (at most `AWAY_TURNS`), the
    /// other does not see it and no shot fired in that turn can hit it? Lost: the other can make sure that there
    /// is no such turn.
    pub fn away(&self, s: &State, i: usize, turns: usize) -> Stand {
        let (mut l, us, them) = self.look(self.away.as_ref().expect("not in `of_feet`"), turns.min(AWAY_TURNS), s, i, self.m.mirrors[0]);
        l.stand(us, them)
    }

    /// The same after each of our moves, one of the turns being over then.
    pub fn away_moves(&self, s: &State, i: usize, turns: usize) -> Moves {
        let (mut l, us, them) = self.look(self.away.as_ref().expect("not in `of_feet`"), turns.min(AWAY_TURNS), s, i, self.m.mirrors[0]);
        l.moves(us, them)
    }

    /// The tiles that a fighter on `them` can neither see nor shoot at in any of the next `turns` turns (at most
    /// `REACH_TURNS`), wherever it goes; `wait`: of the one who would stand there.
    pub fn dark(&self, turns: usize, wait: usize, them: At) -> Board {
        let (m, mut lit) = (self.m, EMPTY);
        for t in tiles_of(self.reach(turns, them)) {
            let i = m.place[t] as usize;
            let (a, b) = (&self.sees[i], &self.hit_to[i * m.waits.len() + wait]);
            (0..WORDS).for_each(|k| lit[k] |= a[k] | b[k]);
        }
        std::array::from_fn(|k| m.floor[k] & !lit[k])
    }

    /// The tiles from which a shot fired in the turn just over hits a fighter that then stands on `us`, at once or
    /// whatever it does as soon as the shot comes into its sight.
    pub fn hit_from(&self, us: At) -> &Board {
        &self.hit_from[self.m.place[us.0 as usize] as usize * self.m.waits.len() + us.1]
    }

    // ---------------------------------------------------------------- in the air, and on foot

    /// Every shot and blast of the other's in the air, with the moves of `i` that leave a way out of it.
    pub fn air(&self, e: &Engine, s: &State, i: usize) -> Vec<Air> {
        let (d, o) = (&self.dodge, 1 - i);
        let shots = s.projectiles().iter().filter(|p| p.owner as usize == o).map(|p| (d.shot(p), p.damage));
        let blasts = s.areas().iter().filter(|a| a.owner as usize == o).map(|a| (d.blast(a, s.tick), a.damage));
        let slow = d.slowing(s, i);
        shots.chain(blasts).map(|(t, hp)| Air { hp: hp_of(e, s, o, hp), out: d.gets_out_after(s, i, &t.with(&slow)) }).collect()
    }

    /// Every shot and blast of the other's in the air with the hp it takes from `i`, and where they slow its step.
    pub fn flying(&self, e: &Engine, s: &State, i: usize) -> (Vec<(Threat, f32)>, Threat) {
        let (d, o) = (&self.dodge, 1 - i);
        let shots = s.projectiles().iter().filter(|p| p.owner as usize == o).map(|p| (d.shot(p), p.damage));
        let blasts = s.areas().iter().filter(|a| a.owner as usize == o).map(|a| (d.blast(a, s.tick), a.damage));
        (shots.chain(blasts).map(|(t, hp)| (t, hp_of(e, s, o, hp) as f32)).collect(), d.slowing(s, i))
    }

    /// The tiles a fighter can be on at the end of one of the next `turns` turns (at most `REACH_TURNS`), its own
    /// with them, with nobody in its way.
    pub fn reach(&self, turns: usize, at: At) -> &Board {
        &self.reach[turns.min(REACH_TURNS)][self.m.place[at.0 as usize] as usize * self.m.waits.len() + at.1]
    }

    /// How many turns a fighter takes to a tile with nobody in its way.
    pub fn turns_to(&self, at: At, to: P) -> usize {
        let m = self.m;
        let from = m.place[at.0 as usize] as usize * m.waits.len() + at.1;
        self.turns[from * m.tiles.len() + m.place[m.tile_at(to) as usize] as usize] as usize
    }

    /// The steps from one tile to another.
    pub fn steps(&self, from: P, to: P) -> u8 {
        let place = |p: P| self.m.place[self.m.tile_at(p) as usize] as usize;
        self.steps[place(from) * self.m.tiles.len() + place(to)]
    }

    /// How many turns a fighter takes to a tile by steps alone, with nobody in its way, whether its dash is ready or not.
    pub fn steps_to(&self, at: At, to: P) -> usize {
        let w = self.m.waits[at.1];
        match self.steps(self.m.tile(at.0), to) {
            0 => 0,
            n => (w.step.max(w.held) + 1 + (n as i32 - 1) * self.pace) as usize,
        }
    }

    /// How large it all is.
    pub fn bytes(&self) -> usize {
        let boards = self.hit_from.len() + self.hit_to.len() + self.sees.len() + self.reach.iter().map(Vec::len).sum::<usize>();
        let taken = |f: &Family| if let Kind::Pad(t) = &f.kind { t.which.len() * 2 + t.boards.len() * std::mem::size_of::<[Board; 2]>() } else { 0 };
        let families = self.races.iter().chain(&self.away).chain(self.push.iter().flat_map(|p| p.1.iter().map(|z| &z.1)));
        families.map(|f| f.small.bytes() + f.m.bytes() + taken(f)).sum::<usize>() + boards * std::mem::size_of::<Board>() + self.turns.len()
    }
}

/// What a hit of fighter `o`'s for `hp` takes now: more with the power-up.
fn hp_of(e: &Engine, s: &State, o: usize, hp: i32) -> i32 {
    let power = e.rules.pickups.as_ref().and_then(|p| p.power).filter(|_| s.fighters[o].power_until != NO_BUFF);
    power.map_or(hp, |p| hp * p.mul_num as i32 / p.mul_den as i32)
}

/// The tiles of a board, by their number on the map.
pub fn tiles_of(b: &Board) -> impl Iterator<Item = usize> + '_ {
    b.iter().enumerate().flat_map(|(k, w)| std::iter::successors(Some(*w), |w| Some(w & w.wrapping_sub(1))).take_while(|w| *w != 0).map(move |w| k * 64 + w.trailing_zeros() as usize))
}

/// By one tile and the wait of the fighter on the other: the boards the other way round.
fn turned(m: &MoveMap, to: &[Board]) -> Vec<Board> {
    let n = m.waits.len();
    let mut out = vec![EMPTY; to.len()];
    for (i, t) in m.tiles.iter().enumerate() {
        for w in 0..n {
            for b in tiles_of(&to[i * n + w]) {
                put(&mut out[m.place[b] as usize * n + w], *t as usize, true);
            }
        }
    }
    out
}

fn races(e: &Engine, whole: &MoveMap) -> (Vec<Family>, Vec<(usize, Mirror)>) {
    let (w, h) = (whole.w, whole.h);
    let at = |p: P| p[1] as usize * w + p[0] as usize;
    let (mut done, mut out, mut pads): (Vec<P>, Vec<Family>, Vec<(usize, Mirror)>) = (Vec::new(), Vec::new(), Vec::new());
    for (pi, d) in e.map.pads.iter().enumerate() {
        let same = done.iter().enumerate().find_map(|(k, p)| whole.mirrors.iter().find(|m| flip(w, h, at(d.pos), **m) == at(*p)).map(|m| (k, *m)));
        pads.push(same.unwrap_or_else(|| {
            out.push(race(e, pi));
            done.push(d.pos);
            (done.len() - 1, whole.mirrors[0])
        }));
    }
    (out, pads)
}

/// Who is sure of a pad: with something on it, worked out until nothing changes, and a turn back for each turn before.
fn race(e: &Engine, pi: usize) -> Family {
    let (w, h, p) = (e.map.w as usize, e.map.h as usize, e.map.pads[pi].pos);
    let at = p[1] as usize * w + p[0] as usize;
    // (only the mirrors that leave the pad where it is)
    let m = MoveMap::new(e, |x| flip(w, h, at, x) == at);
    let taken = Taken::new(e, &m, pi);
    let mut sure = m.none();
    loop {
        let next = m.back_by(None, None, |hi, ga, gb| Some(taken.at(hi, ga, gb)), &sure);
        if next == sure {
            break;
        }
        sure = next;
    }
    let mut small = Small::default();
    let mut sets = vec![[small.add(&m, &sure); 2]];
    for _ in 0..PAD_TURNS {
        sure = m.back(None, None, &sure);
        sets.push([small.add(&m, &sure); 2]);
    }
    small.known = HashMap::new();
    let then = (0..sets.len()).map(|k| sets[k.saturating_sub(1)]).collect();
    Family { m, small, now: sets, then, kind: Kind::Pad(taken) }
}

/// Who stays out of a wall push for good, for every size the zone has in a match.
fn push(e: &Engine, m: &MoveMap) -> Option<(usize, Vec<(i32, Family)>)> {
    let (burst, tiles, cooldown) = e.rules.attacks.iter().enumerate().find_map(|(i, a)| match a.kind {
        AttackKind::Burst { push } => Some((i, push, a.cooldown as usize)),
        _ => None,
    })?;
    let mut zones: Vec<i32> = (0..=e.rules.max_ticks).map(|t| zone_radius_at(&e.rules, &e.map, t)).collect();
    zones.dedup();
    let slams = lands(m, e, tiles);
    let of = |radius: i32| {
        let mut small = Small::default();
        // out of the zone is as bad as into a wall
        let inside = m.layer(|a, _, _, _| chebyshev(a, e.map.center) <= radius);
        let outside = m.swapped(&m.outside(&inside));
        let slam = slams.or(&outside);
        let mut clear = m.outside(&m.swapped(&slams));
        clear.meet(&inside);
        let [out, harmless] = stays(m, &clear, Some(&inside), tiles, cooldown);
        let force = forced(m, &slam, usize::MAX);
        let kind = Kind::Push([[small.add(m, &harmless), small.add(m, &slam)], [small.add(m, &inside), small.add(m, &outside)]]);
        // a turn that starts with the push p ticks away ends where it stays out after p - 1 turns more
        let (mut sure, mut lost) = (m.back(None, Some(&inside), &out), force.or(&outside));
        let mut then = vec![[small.add(m, &out), small.add(m, &slam.or(&force))]];
        let mut now = Vec::new();
        for _ in 0..=cooldown {
            let sets = [small.add(m, &sure), small.add(m, &lost)];
            now.push(sets);
            then.push(sets);
            (sure, lost) = (m.back(None, Some(&inside), &sure), m.back(Some(&outside), None, &lost));
        }
        then.pop();
        small.known = HashMap::new();
        (radius, Family { m: m.clone(), small, now, then, kind })
    };
    Some((burst, zones.into_iter().map(of).collect()))
}

fn away(e: &Engine, m: &MoveMap, hit_from: &[Board]) -> Family {
    let n = m.waits.len();
    let gone = m.layer(|a, b, wa, _| {
        let w = m.waits.iter().position(|w| *w == wa).unwrap();
        !can_see(&e.rules, &e.map, a, b) && !bit(&hit_from[m.place[m.tile_at(a) as usize] as usize * n + w], m.tile_at(b) as usize)
    });
    // (the other first)
    let not = m.swapped(&m.outside(&gone));
    let mut small = Small::default();
    let kind = Kind::Away(small.add(m, &gone));
    let nowhere = [small.add(m, &m.none()), small.add(m, &m.outside(&m.none()))];
    let (mut now, mut then) = (vec![nowhere], vec![nowhere]);
    let (mut sure, mut lost) = (gone.clone(), not.clone());
    for _ in 0..AWAY_TURNS {
        then.push([small.add(m, &sure), small.add(m, &lost)]);
        (sure, lost) = (m.back(None, None, &sure), m.back(None, None, &lost));
        now.push([small.add(m, &sure), small.add(m, &lost)]);
        sure.join(&gone);
        lost.meet(&not);
    }
    small.known = HashMap::new();
    Family { m: m.clone(), small, now, then, kind }
}

/// How many steps it takes from every floor tile to every other (u8::MAX: there is no way).
fn steps(e: &Engine, m: &MoveMap) -> Vec<u8> {
    let n = m.tiles.len();
    parallel(n, |a| {
        let mut out = vec![u8::MAX; n];
        let mut next = std::collections::VecDeque::from([a]);
        out[a] = 0;
        while let Some(k) = next.pop_front() {
            let p = m.tile(m.tiles[k]);
            for d in (0..8).filter(|d| !e.map.step_blocked(p, *d as u8)) {
                let to = m.place[m.tile_at([p[0] + DIR_VEC[d][0], p[1] + DIR_VEC[d][1]]) as usize] as usize;
                if out[to] == u8::MAX {
                    out[to] = out[k] + 1;
                    next.push_back(to);
                }
            }
        }
        out
    }).concat()
}

/// Where a fighter can be within so many turns, and how many it takes to every tile.
fn reach(m: &MoveMap) -> (Vec<Vec<Board>>, Vec<u8>) {
    let (n, t) = (m.waits.len(), m.tiles.len());
    let mut now: Vec<Board> = m.tiles.iter().flat_map(|a| {
        let mut b = EMPTY;
        put(&mut b, *a as usize, true);
        vec![b; n]
    }).collect();
    let mut turns = vec![u8::MAX; t * n * t];
    let mut out = Vec::new();
    for k in 0..u8::MAX {
        let mut new = false;
        for (b, to) in now.iter().zip(turns.chunks_mut(t)) {
            tiles_of(b).for_each(|x| {
                let x = &mut to[m.place[x] as usize];
                (new, *x) = (new || *x == u8::MAX, (*x).min(k));
            });
        }
        if out.len() <= REACH_TURNS {
            out.push(now.clone());
        }
        if !new && k as usize > REACH_TURNS {
            break;
        }
        now = parallel(now.len(), |i| {
            let (a, w) = (m.tiles[i / n], i % n);
            let mut b = now[i];
            for go in 0..GOS {
                let Some(w2) = m.may(a, w, go) else { continue };
                let from = &now[m.place[m.solo[i / n][go].unwrap() as usize] as usize * n + w2];
                (0..WORDS).for_each(|k| b[k] |= from[k]);
            }
            b
        });
    }
    (out, turns)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movemap::position;
    use crate::state::{FState, Fighter};
    use crate::turn::{AttackIn, TargetIn};
    use crate::RawTurn;

    struct Dice(u64);
    impl Dice {
        fn below(&mut self, n: usize) -> usize {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((self.0 >> 33) % n as u64) as usize
        }
    }

    fn facts() -> (&'static Facts, Engine) {
        let e = Engine::shipped("columns-21");
        (Facts::of(&e), e)
    }

    /// Two fighters anywhere, no more than `apart` tiles from each other, with any waits of the map; with `odd` one of
    /// them may be slowed or stunned and frost may be about to go off near them.
    fn some(f: &Facts, e: &Engine, dice: &mut Dice, apart: i32, odd: bool) -> State {
        let m = &f.m;
        loop {
            let (a, b) = (m.tiles[dice.below(m.tiles.len())], m.tiles[dice.below(m.tiles.len())]);
            if a == b || chebyshev(m.tile(a), m.tile(b)) > apart {
                continue;
            }
            let w = [0; 2].map(|_| m.waits[if dice.below(3) == 0 { 0 } else { dice.below(m.waits.len()) }]);
            let mut s = position(e, [m.tile(a), m.tile(b)], w);
            s.tick = 40;
            for i in 0..2 {
                if w[i].held > 0 {
                    s.fighters[i].state_end = s.tick + w[i].held - 1;
                }
            }
            if odd {
                let (i, kind) = (dice.below(2), dice.below(3));
                if kind == 0 && w[i].held == 0 {
                    s.fighters[i].cd_move = 2 + dice.below(2) as i32;
                } else if kind == 1 && w[i].held == 0 {
                    (s.fighters[i].state, s.fighters[i].state_end) = (FState::Stunned, s.tick + dice.below(3) as i32);
                } else {
                    let AttackKind::Area { fuse, radius, slow, .. } = e.rules.attacks[f.dodge.frost].kind else { unreachable!() };
                    let mut at = s.fighters[i].pos;
                    at[0] += dice.below(3) as i32 - 1;
                    if !m.is_floor(at) {
                        continue;
                    }
                    let left = dice.below(fuse as usize) as i32;
                    s.areas[0] = crate::state::Area { pos: at, radius, slow, owner: 1 - i as u8, launched_tick: s.tick + left - fuse, explodes_tick: s.tick + left, damage: 1, ..crate::state::EMPTY_AREA };
                    s.n_areas = 1;
                }
            }
            (0..e.map.pads.len()).for_each(|p| (s.pads[p].available, s.pads[p].respawn_tick) = (false, 999));
            return s;
        }
    }

    /// The goes a fighter has, as the engine has them.
    fn may(f: &Facts, s: &State, x: usize) -> Vec<usize> {
        let (t, w) = (f.m.tile_at(s.fighters[x].pos), wait_of(s, x));
        (0..GOS).filter(|g| f.m.solo[f.m.place[t as usize] as usize][*g].is_some()).filter(|g| match kind(*g) {
            0 => true,
            1 => w.held == 0 && w.step == 0,
            _ => w.held == 0 && w.dash == 0,
        }).collect()
    }

    /// Checks one question of fighter `i` in `s` against the engine: we are sure exactly where a move is sure whatever
    /// they reply, it is lost exactly where one of theirs is whatever we do, and what is said of a move is what is
    /// said of the engine's next position. `then` gets that and who took a pad.
    fn agrees(f: &Facts, e: &Engine, s: &State, i: usize, now: Stand, moves: Moves, then: impl Fn(&State, Option<usize>) -> Stand) {
        let (ours, theirs) = (may(f, s, i), may(f, s, 1 - i));
        let (mut all, mut events) = ([[Stand::Open; GOS]; GOS], Vec::new());
        for &ga in &ours {
            for &gb in &theirs {
                let (mut n, mut t) = (*s, [RawTurn::IDLE; 2]);
                (t[i], t[1 - i]) = (turn_of(ga), turn_of(gb));
                e.step_events(&mut n, &t, &mut events);
                all[ga][gb] = then(&n, events.iter().find_map(|x| if let Event::Pickup { fighter, .. } = x { Some(*fighter as usize - 1) } else { None }));
            }
        }
        let brief = || format!("fighter {i} of {:?}, blasts {:?}", s.fighters.map(|f| (f.pos, f.cd_move, f.cd_dash, f.state, f.state_end)), s.areas());
        for ga in 0..GOS {
            let said = moves[ga].map(|r| (r.all as usize, r.sure as usize, r.lost as usize));
            let count = |x: Stand| theirs.iter().filter(|gb| all[ga][**gb] == x).count();
            assert_eq!(said, ours.contains(&ga).then(|| (theirs.len(), count(Stand::Sure), count(Stand::Lost))), "move {ga}, {}", brief());
        }
        assert_eq!(now == Stand::Sure, ours.iter().any(|ga| theirs.iter().all(|gb| all[*ga][*gb] == Stand::Sure)), "{}", brief());
        assert_eq!(now == Stand::Lost, theirs.iter().any(|gb| ours.iter().all(|ga| all[*ga][*gb] == Stand::Lost)), "{}", brief());
    }

    #[test]
    fn a_pad_is_said_as_the_engine_plays_it() {
        let (f, e) = facts();
        let (mut dice, mut seen, mut taken) = (Dice(3), [[0; 3]; 2], [0; 2]);
        for k in 0..3000 {
            let mut s = some(f, &e, &mut dice, 20, k % 3 == 0);
            let (i, pad, clock) = (k % 2, dice.below(e.map.pads.len()), if k % 4 == 0 { 0 } else { dice.below(PAD_TURNS + 1) });
            if clock < 3 && (0..2).all(|x| chebyshev(s.fighters[x].pos, e.map.pads[pad].pos) > 5) {
                continue;
            }
            (s.pads[pad].available, s.pads[pad].respawn_tick) = (clock == 0, s.tick + clock as i32);
            let stand = |s: &State| f.pad(s, i, pad).unwrap();
            let count = std::cell::RefCell::new(&mut taken);
            seen[(clock > 0) as usize][stand(&s) as usize] += 1;
            agrees(f, &e, &s, i, stand(&s), f.pad_moves(&s, i, pad).unwrap(), |n, who| match who {
                Some(x) => {
                    count.borrow_mut()[(x == i) as usize] += 1;
                    if x == i { Stand::Sure } else { Stand::Lost }
                }
                None => stand(n),
            });
        }
        assert!(seen.iter().all(|n| n[0] > 50 && n[2] > 50 && n[1] > 0) && taken.iter().all(|n| *n > 200), "{seen:?} {taken:?}");
    }

    #[test]
    fn a_wall_push_is_said_as_the_engine_plays_it() {
        let (f, e) = facts();
        let burst = f.push.as_ref().unwrap().0;
        let (mut dice, mut seen, mut thrown) = (Dice(5), [0; 3], 0);
        for k in 0..2400 {
            let mut s = some(f, &e, &mut dice, 6, k % 3 == 0);
            let i = k % 2;
            // the whole map, or a zone that stays as it is for a while
            if k % 4 == 0 {
                let z = &e.rules.zone;
                let by = z.start_tick + z.interval * (1 + dice.below(3) as i32) + 2 - s.tick;
                s.tick += by;
                s.fighters.iter_mut().for_each(|x| x.state_end += by);
                s.areas.iter_mut().for_each(|x| (x.launched_tick, x.explodes_tick) = (x.launched_tick + by, x.explodes_tick + by));
                (0..e.map.pads.len()).for_each(|p| s.pads[p].respawn_tick = 9999);
                s.zone_radius = zone_radius_at(&e.rules, &e.map, s.tick - 1);
                assert_eq!(s.zone_radius, zone_radius_at(&e.rules, &e.map, s.tick + ZONE_AHEAD + 1));
                if (0..2).any(|x| chebyshev(s.fighters[x].pos, e.map.center) > s.zone_radius) {
                    continue;
                }
            }
            let cd = if k % 3 != 1 { 0 } else { dice.below(e.rules.attacks[burst].cooldown as usize + 1) };
            s.fighters[1 - i].cd_attack[burst] = cd as i32;
            let (now, moves) = (f.push(&e, &s, i).unwrap(), f.push_moves(&e, &s, i).unwrap());
            seen[now as usize] += 1;
            // (out of the zone it is lost, though the next position would be looked at without the zone)
            let out = |n: &State| chebyshev(n.fighters[i].pos, e.map.center) > s.zone_radius;
            if cd > 0 {
                agrees(f, &e, &s, i, now, moves, |n, _| if out(n) { Stand::Lost } else { f.push(&e, n, i).unwrap() });
                continue;
            }
            if s.n_areas == 0 {
                assert_eq!(now == Stand::Sure, moves.iter().flatten().any(|r| r.stand() == Stand::Sure));
            }
            // after a sure move, with the push made or not: it meets no wall, and we are as sure as before
            for ga in (0..GOS).filter(|g| moves[*g].is_some_and(|r| r.stand() == Stand::Sure)) {
                for gb in may(f, &s, 1 - i) {
                    for attack in [AttackIn::None, AttackIn::Named { attack: burst as u8, target: TargetIn::Missing }] {
                        let (mut n, mut t) = (s, [RawTurn::IDLE; 2]);
                        (t[i], t[1 - i]) = (turn_of(ga), RawTurn { attack, ..turn_of(gb) });
                        let hit = e.step(&mut n, &t).slammed[i];
                        thrown += (n.fighters[i].hp < s.fighters[i].hp) as i32;
                        assert!(!hit && !out(&n) && f.push(&e, &n, i) == Some(Stand::Sure), "{ga} {gb} {attack:?} {:?} {:?}", s.fighters.map(|f| (f.pos, f.cd_move, f.cd_dash, f.state, f.state_end)), s.areas());
                    }
                }
            }
        }
        assert!(seen[0] > 500 && seen[1] > 50 && seen[2] > 20 && thrown > 100, "{seen:?} {thrown}");
    }

    /// With the push ready: where it is said to be lost the other has a reply after which we are in a wall, or it is
    /// said to be lost still, whatever we do. And a move that is sure in frost is sure after the frost is thrown.
    #[test]
    fn lost_stays_lost_and_frost_is_foreseen() {
        let (f, e) = facts();
        let burst = f.push.as_ref().unwrap().0;
        let frost = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Area { .. })).unwrap();
        let (mut dice, mut lost, mut held, mut slowed, mut thrown, mut worse) = (Dice(11), 0, 0, 0, 0, 0);
        for k in 0..1500 {
            let mut s = some(f, &e, &mut dice, 4, k % 2 == 0);
            let i = k % 2;
            (s.fighters[1 - i].cd_attack[burst], s.fighters[1 - i].cd_attack[frost]) = (0, 0);
            let still = s.fighters[1 - i].state != FState::Idle;
            let (ours, theirs) = (may(f, &s, i), may(f, &s, 1 - i));
            let play = |ga: usize, gb: usize, attack: AttackIn| {
                let (mut n, mut t) = (s, [RawTurn::IDLE; 2]);
                (t[i], t[1 - i]) = (turn_of(ga), RawTurn { attack, ..turn_of(gb) });
                (e.step(&mut n, &t).slammed[i], n)
            };
            let push = AttackIn::Named { attack: burst as u8, target: TargetIn::Missing };
            if f.push(&e, &s, i) == Some(Stand::Lost) {
                lost += 1;
                held += still as i32;
                slowed += s.fighters.iter().any(|x| x.cd_move > 1) as i32;
                let gone = |ga: usize, gb: usize| play(ga, gb, push).0 || f.push(&e, &play(ga, gb, AttackIn::None).1, i) == Some(Stand::Lost);
                assert!(theirs.iter().any(|gb| ours.iter().all(|ga| gone(*ga, *gb))), "{:?} {:?}", s.fighters.map(|f| (f.pos, f.cd_move, f.cd_dash, f.state, f.state_end)), s.areas());
            }
            let (plain, moves) = (f.push_moves(&e, &s, i).unwrap(), f.push_moves_in_frost(&e, &s, i).unwrap());
            for ga in 0..GOS {
                let (Some(p), Some(r)) = (plain[ga], moves[ga]) else { assert!(plain[ga].is_none() && moves[ga].is_none()); continue };
                assert!(r.sure <= p.sure && r.lost >= p.lost && r.all == p.all);
                worse += (p.stand() == Stand::Sure && r.stand() != Stand::Sure) as i32;
                if r.stand() == Stand::Sure {
                    for gb in &theirs {
                        let at = play(ga, *gb, AttackIn::None).1.fighters[i].pos;
                        let (hit, n) = play(ga, *gb, AttackIn::Named { attack: frost as u8, target: TargetIn::Tile(at) });
                        thrown += (n.n_areas > s.n_areas) as i32;
                        assert!(!hit && f.push(&e, &n, i) == Some(Stand::Sure), "{ga} {gb} {:?} {:?}", s.fighters.map(|f| (f.pos, f.cd_move, f.cd_dash, f.state, f.state_end)), s.areas());
                    }
                }
            }
        }
        assert!(lost > 40 && held > 2 && slowed > 2 && thrown > 1000 && worse > 50, "{lost} {held} {slowed} {thrown} {worse}");
    }

    /// A fighter that is not in the next zone yet and makes only sure moves is in it when it closes, and never out before;
    /// now and then the other stands in its way (not one time in 200).
    #[test]
    fn who_stays_sure_walks_with_the_zone() {
        let (f, e) = facts();
        let (mut dice, mut walks, mut stuck, mut late) = (Dice(9), 0, 0, 0);
        let z = &e.rules.zone;
        for k in 0..6000 {
            let mut s = some(f, &e, &mut dice, 20, false);
            let i = k % 2;
            let first = z.start_tick + z.interval * (1 + dice.below(3) as i32) - 1 - dice.below(20) as i32;
            s.fighters.iter_mut().for_each(|x| x.state_end += first - s.tick);
            (s.tick, s.zone_radius) = (first, zone_radius_at(&e.rules, &e.map, first - 1));
            (0..e.map.pads.len()).for_each(|p| s.pads[p].respawn_tick = 9999);
            let next = zone_radius_at(&e.rules, &e.map, first + 24);
            let out = |s: &State| chebyshev(s.fighters[i].pos, e.map.center);
            if next == s.zone_radius || out(&s) > s.zone_radius || out(&s) <= next || f.push(&e, &s, i) != Some(Stand::Sure) {
                continue;
            }
            walks += 1;
            for _ in 0..30 {
                // (once in the next zone the map says it for that one, and it may not be sure there)
                if out(&s) <= next {
                    break;
                }
                let moves = f.push_moves(&e, &s, i).unwrap();
                let sure: Vec<usize> = (0..GOS).filter(|g| moves[*g].is_some_and(|r| r.stand() == Stand::Sure)).collect();
                if sure.is_empty() {
                    stuck += 1;
                    break;
                }
                let theirs = may(f, &s, 1 - i);
                let mut t = [RawTurn::IDLE; 2];
                (t[i], t[1 - i]) = (turn_of(sure[dice.below(sure.len())]), turn_of(theirs[dice.below(theirs.len())]));
                e.step(&mut s, &t);
                assert_eq!(s.fighters[i].ticks_outside, 0);
            }
            late += (out(&s) > next) as i32;
        }
        assert!(walks > 1000 && late == stuck && stuck * 200 < walks, "{walks} {stuck} {late}");
    }

    #[test]
    fn getting_away_is_said_as_the_engine_plays_it() {
        let (f, e) = facts();
        let (mut dice, mut seen) = (Dice(6), [0; 3]);
        for k in 0..1500 {
            let s = some(f, &e, &mut dice, 9, k % 3 == 0);
            let (i, turns) = (k % 2, 1 + k % AWAY_TURNS);
            seen[f.away(&s, i, turns) as usize] += 1;
            agrees(f, &e, &s, i, f.away(&s, i, turns), f.away_moves(&s, i, turns), |n, _| {
                // (slowed or stunned: how it stands to shots is not on the map, the fact takes it as not slowed)
                let [us, them] = [i, 1 - i].map(|x| (f.m.tile_at(n.fighters[x].pos), near(f.m, wait_of(n, x))));
                let gone = !can_see(&e.rules, &e.map, n.fighters[0].pos, n.fighters[1].pos) && !bit(f.hit_from(us), them.0 as usize);
                if gone { Stand::Sure } else if turns == 1 { Stand::Lost } else { f.away(n, i, turns - 1) }
            });
        }
        assert!(seen.iter().all(|n| *n > 20), "{seen:?}");
    }

    /// A shot fired in the engine at a fighter that stands still until it sees it: it is hit, or can no longer get out
    /// of the way, only from the tiles the board has; and from each of those some aim does it.
    #[test]
    fn a_blind_shot_hits_from_where_it_is_said_to() {
        let (f, e) = facts();
        let gun = f.dodge.gun;
        let (mut dice, mut hits, mut clear) = (Dice(7), 0, 0);
        // is the fighter on `a` hit by the shot from `b` in this direction?
        let hit = |a: At, b: u16, dir: P| -> bool {
            let mut p = crate::step::fired(&e.rules, gun, f.m.tile(b), dir).unwrap();
            let (at, w) = (f.m.tile(a.0), f.m.waits[a.1]);
            let t = f.dodge.shot(&p);
            let mut tiles = Vec::new();
            for k in 0..t.hits.len() {
                let on = crate::step::fly_on(&e.map, &mut p, &mut tiles);
                // (a dash is over before the shot of its turn flies)
                if bit(&t.hits[k], a.0 as usize) && !(k == 0 && w.held > 0) {
                    return true;
                }
                if on && can_see(&e.rules, &e.map, at, p.pos) {
                    // the turn it fires in is over after k = 0
                    let left = |x: i32| (x - k as i32).max(0);
                    let held = left(w.held);
                    let g = Fighter { pos: at, cd_move: left(w.step), cd_dash: left(w.dash), state: if held > 0 { FState::Recovering } else { FState::Idle }, state_end: 9 + held, ..e.new_match(0).fighters[0] };
                    return !f.dodge.gets_out(&g, 10, &super::super::dangers::Threat { hits: t.hits[k + 1..].to_vec(), slows: Vec::new() });
                }
            }
            false
        };
        let dirs: Vec<P> = (-12..=12).flat_map(|y| (-12..=12).map(move |x| [x, y])).filter(|d| *d != [0, 0]).collect();
        for _ in 0..6000 {
            let (a, w, b) = (f.m.tiles[dice.below(f.m.tiles.len())], dice.below(f.m.waits.len()), f.m.tiles[dice.below(f.m.tiles.len())]);
            if a == b || chebyshev(f.m.tile(a), f.m.tile(b)) > 9 {
                continue;
            }
            let said = bit(f.hit_from((a, w)), b as usize);
            let found = dirs.iter().any(|d| hit((a, w), b, *d));
            assert!(said || !found, "{:?} {:?} {:?}", f.m.tile(a), f.m.waits[w], f.m.tile(b));
            // (aims that are finer than those tried here are few)
            if said {
                hits += 1;
                clear += !found as usize;
            }
        }
        assert!(hits > 200 && clear * 20 < hits, "{hits} {clear}");
    }

    #[test]
    fn reach_and_dark_are_what_walking_gives() {
        let (f, e) = facts();
        let mut dice = Dice(8);
        for _ in 0..300 {
            let at = (f.m.tiles[dice.below(f.m.tiles.len())], dice.below(f.m.waits.len()));
            let mut now = std::collections::HashSet::from([at]);
            for turns in 1..=REACH_TURNS {
                now = now.iter().flat_map(|(t, w)| (0..GOS).filter_map(|g| Some((f.m.solo[f.m.place[*t as usize] as usize][g]?, f.m.may(*t, *w, g)?)))).collect();
                let tiles: std::collections::HashSet<usize> = now.iter().map(|x| x.0 as usize).collect();
                assert!(tiles.iter().all(|t| bit(f.reach(turns, at), *t) && f.turns_to(at, f.m.tile(*t as u16)) <= turns));
                let all: Vec<usize> = f.m.tiles.iter().map(|t| *t as usize).filter(|t| f.turns_to(at, f.m.tile(*t as u16)) <= turns).collect();
                assert_eq!(all, tiles_of(f.reach(turns, at)).collect::<Vec<_>>());
                let (wait, dark) = (dice.below(f.m.waits.len()), f.dark(turns, 0, at));
                for t in tiles_of(&dark) {
                    assert!(tiles.iter().all(|x| !can_see(&e.rules, &e.map, f.m.tile(*x as u16), f.m.tile(t as u16)) && !bit(f.hit_from((t as u16, 0)), *x)));
                }
                assert!(tiles_of(&f.dark(turns, wait, at)).all(|t| !tiles.contains(&t)));
            }
        }
        assert!(f.m.tiles.iter().all(|t| f.turns_to((f.m.tiles[0], 0), f.m.tile(*t)) < 60));
        eprintln!("{} MB", f.bytes() >> 20);
    }
}
