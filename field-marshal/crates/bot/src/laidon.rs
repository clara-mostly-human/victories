//! What to play where shots are in the air, from an answer solved without them (Mike, Dec 22 2026: positions are solved and
//! stored without shots, and a mask lays the shots on top).
//!
//!     let book = Book::open("solved.store", 5, 7)?;              // the answers
//!     let gives = GivesBook::open("solved.store.gives")?;        // what every move gives up beside each answer
//!     let kin = FamilyBook::open("solved.store.kin")?;           // the solved positions' relatives
//!     let l = laidon::ask(&engine, &believed, seat, &book, Some(&gives), Some(&kin), &[], u);                      // u in 0..1
//!     l.filter(|l| l.sure()).map(|l| l.turn)
//!
//! THE RULE: the position as it is, where the store has it. Else the position without its shots: each move has what it gives up there
//! (`grow3 --values`) plus what the shots cost it (`shotmask::costs`), and the least sum is played. Of the solved turns that come to
//! that least sum one is drawn by its odds, so that a mix stays one. Where that is not in the store either and frost is in the air,
//! the position without both, the frost laid on like the shots (`shotmask::costs_with_frost`).
//!
//! An answer from before `--values` only says which turns are best. Then one of these is played if no shot costs it anything; else
//! there is no answer here (None), and the search decides.
//!
//! RELATIVES: where none of these is solved, an answer of a position on the same tiles does that is no better for the fighter in what
//! the two have at hand (`crate::family`: waits, frost in the air, power-up, hp): what it makes sure of there it makes sure of here.
//! `Laid::kin` says so. Where the fighter has more at hand than there (`Laid::sure` is false) the answer never uses it: look for
//! something better, with `Laid::least` as what the known turn makes sure of.
//!
//! FOR SURE: `known` says which of the 17 moves are out and what each gives up at least, and which turns are safe, in just this
//! position. A move with no word on it has not been looked at; what the fighter has ready and the solved position had not
//! is never ruled out by an answer that could not use it.
//!
//!     let k = laidon::known(&engine, &believed, seat, &book, &gives, Some(&kin))?;
//!     let out = k.out(0.5, 5);                                   // [(move, hp at least)] over 5 ticks or more: leave them out
//!     let safe = k.safe(0.5);                                    // [(turn, odds)] that together give up no more than that
//! Priced at 5 ticks with all that is in the air, positions lost to a strong opponent: own answers right in 29 of 33 (0.6 hp given
//! up), sure relatives in 18 of 21 (0.6), the others in 21 of 33 (3.4). Without shots in the air: 8 of 8, and 23 of 32 (0.8).
//!
//! The numbers are in a store file of their own beside the answers, under the same keys (`Gives::answer`), made by `givesadd`.
//! As with `solved`: pass what the seat believes, with the opponent in sight.

use crate::family::FamilyBook;
use crate::shotmask::{bounds, costs, costs_with_frost, slot, TICKS};
use crate::solved::{window, Book, Choice, Found};
use crate::store::{pack, unpack, Answer, Store, Sure, Sym, Table, MOVES, PARTS};
use crate::window::Window;
use crate::worked::{given, gives};
use std::cell::OnceCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, RwLock};
use std::time::{Instant, SystemTime};
use victris_engine::geom::P;
use victris_engine::turn::{AttackIn, DirIn, RawTurn};
use victris_engine::{Engine, State};

/// Sums no farther apart than this many hp are the same.
const SAME: f32 = 0.05;

/// Seconds between two looks at whether the file has been replaced.
const LOOK_AGAIN: u64 = 5;

/// The best turn with one move.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Give {
    pub turn: RawTurn,
    /// the hp it gives up against the other's best play
    pub hp: f32,
    /// over how many ticks fewer than the answer's this was worked out
    pub fewer: u32,
}

/// What each move of a fighter gives up in a position. A move that is not in it can't be made, does what another does, or was not
/// worked out.
#[derive(Clone, PartialEq, Debug)]
pub struct Gives {
    pub depth: u32,
    pub worth: f32,
    pub all: Vec<Give>,
}

impl Gives {
    /// As a store keeps it, for the fighter at `o`. A store's answer has room for 16 turns: of 17 the worst is left out.
    pub fn answer(&self, o: P, sym: Sym) -> Option<Answer> {
        let mut l: Vec<&Give> = self.all.iter().collect();
        l.sort_by(|a, b| a.hp.total_cmp(&b.hp));
        l.truncate(MOVES * PARTS);
        let moves = l.iter().map(|g| Some((pack(&g.turn, o, sym)?, given(g.hp as f64, g.fewer) / 65535.0))).collect::<Option<Vec<_>>>()?;
        Some(Answer { depth: self.depth as u8, worth: self.worth, moves, cut: false, sure: Sure::Unknown, kill: true })
    }

    pub fn of(a: &Answer, o: P, sym: Sym) -> Gives {
        let one = |m: &(u32, f32)| {
            let (hp, fewer) = gives((m.1 * 65535.0).round());
            Give { turn: unpack(m.0, o, sym), hp: hp as f32, fewer }
        };
        Gives { depth: a.depth as u32, worth: a.worth, all: a.moves.iter().map(one).collect() }
    }
}

type Mark = Option<(SystemTime, u64)>;

fn mark(path: &Path) -> Mark {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

struct Open {
    store: Store,
    table: Table,
    of: Mark,
}

fn load(path: &Path) -> std::io::Result<Open> {
    let of = mark(path);
    let store = Store::open(path)?;
    Ok(Open { table: store.table()?, store, of })
}

/// The file of `Gives`, open for any number of threads. One that takes its place is taken up within seconds.
pub struct GivesBook {
    path: PathBuf,
    open: Arc<RwLock<Arc<Open>>>,
    start: Instant,
    looked: AtomicU64,
}

impl GivesBook {
    pub fn open(path: impl AsRef<Path>) -> std::io::Result<GivesBook> {
        let path = path.as_ref().to_path_buf();
        Ok(GivesBook { open: Arc::new(RwLock::new(Arc::new(load(&path)?))), path, start: Instant::now(), looked: AtomicU64::new(0) })
    }

    fn look_again(&self) {
        let (now, last) = (self.start.elapsed().as_secs(), self.looked.load(Relaxed));
        if now < last + LOOK_AGAIN || self.looked.compare_exchange(last, now, Relaxed, Relaxed).is_err() {
            return;
        }
        let of = mark(&self.path);
        if of.is_none() || of == self.open.read().unwrap_or_else(|p| p.into_inner()).of {
            return;
        }
        let (path, open) = (self.path.clone(), self.open.clone());
        std::thread::spawn(move || {
            if let Ok(new) = load(&path) {
                *open.write().unwrap_or_else(|p| p.into_inner()) = Arc::new(new);
            }
        });
    }

    /// What each move of fighter `x` gives up in `s`, beside its answer over `depth` ticks.
    pub fn find(&self, e: &Engine, s: &State, x: usize, depth: u32) -> Option<Gives> {
        self.look_again();
        let open = self.open.read().unwrap_or_else(|p| p.into_inner()).clone();
        let (key, sym) = crate::solved::window(e).key(s, x, depth);
        Some(Gives::of(&open.store.get_at(&open.table, key)?, s.fighters[x].pos, sym))
    }
}

/// The position without its shots, and without the frost in the air too.
pub fn without(s: &State, frost: bool) -> State {
    let mut bare = *s;
    bare.n_projectiles = 0;
    if frost {
        bare.n_areas = 0;
    }
    bare
}

/// Which position an answer is of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Of {
    /// as it is, shots and all
    Whole,
    WithoutShots,
    WithoutShotsAndFrost,
}

/// Whose answer it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kin {
    /// the position's own
    Same,
    /// a relative's, where only the other has less at hand here than there
    Theirs,
    /// a relative's, where the fighter itself has more at hand here (the other may have less too): there can be a better turn, one
    /// that uses it
    Ours,
    /// as `Ours`, and other relatives say that there is no turn that makes sure of more hp
    OursSettled,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Laid {
    pub turn: RawTurn,
    /// the hp it gives up, by the answer and the shots together
    pub hp: f32,
    /// ticks solved
    pub depth: u32,
    pub of: Of,
    pub kin: Kin,
    /// the worth of the answer: what the fighter makes sure of without what `of` leaves out
    pub least: f32,
    /// the most it could get, where a relative says so (of its own answer: the same as `least`)
    pub most: Option<f32>,
}

impl Laid {
    /// Can it be played as it is? Not where the fighter has more at hand than in the solved position, also where the hp say that nothing
    /// better is there: the answer cannot use it and says to stand still where a shot is ready (training, Dec 22). `known` says what
    /// such an answer is good for.
    pub fn sure(&self) -> bool {
        matches!(self.kin, Kin::Same | Kin::Theirs)
    }
}

/// Can fighter `x` make this turn in `s`, as far as what it has to wait for goes?
fn ready(s: &State, x: usize, t: &RawTurn) -> bool {
    let f = &s.fighters[x];
    let weapon = match t.attack {
        AttackIn::Named { attack, .. } => f.cd_attack.get(attack as usize).is_some_and(|c| *c <= 0),
        _ => true,
    };
    weapon && (t.dash == DirIn::None || f.cd_dash <= 0) && (t.dash != DirIn::None || t.mv == DirIn::None || f.cd_move <= 0)
}

/// The rule: the turn and the hp it gives up in all. `shots`: what each move costs beside the answer `f` with its `gives`. `liked`:
/// turns that are played before others that are as good (the search's own), as far as the answer says that they are. `u` in 0..1 draws.
pub fn lay_on(shots: &[i32; 17], f: &Found, gives: Option<&Gives>, liked: &[RawTurn], u: f64) -> Option<(RawTurn, f32)> {
    let of = |t: &RawTurn| shots[slot(t)] as f32;
    // the turns the answer itself calls best: they give up nothing
    let choice = f.choice();
    let good: Vec<RawTurn> = match &choice {
        Choice::Drawn => Vec::new(),
        Choice::Among(l) => l.clone(),
        // (only one such turn was found, nobody looked at the others: the numbers know more)
        Choice::Free { known: false } if gives.is_some() => {
            let nothing = |t: &RawTurn| gives.is_some_and(|g| g.all.iter().any(|g| slot(&g.turn) == slot(t) && g.hp <= SAME));
            liked.iter().copied().filter(nothing).collect()
        }
        // (without the numbers: the solved turn, and what the search likes. Any other turn is a guess: dashes that no shot meets
        // gave up 14 hp on average in 11 hard positions, Dec 22)
        Choice::Free { known: false } => liked.to_vec(),
        // (steps first: a dash is gone for 12 ticks)
        Choice::Free { known: true } => liked.iter().copied().chain((0..8).map(RawTurn::step)).chain([RawTurn::IDLE]).chain((0..8).map(RawTurn::dash)).collect(),
    };
    let solved = f.mix.iter().map(|m| m.0).chain(good.iter().copied()).map(|t| of(&t)).fold(f32::INFINITY, f32::min);
    let beside = gives.map_or(&[][..], |g| &g.all).iter().map(|g| g.hp + of(&g.turn)).fold(f32::INFINITY, f32::min);
    let least = solved.min(beside);
    if gives.is_none() && choice != (Choice::Free { known: true }) && least > SAME {
        return None;
    }
    let fits = |t: &RawTurn| of(t) <= least + SAME;
    if let Some(t) = liked.iter().find(|t| good.contains(t) && fits(t)) {
        return Some((*t, of(t)));
    }
    let mix: Vec<(RawTurn, f32)> = f.mix.iter().filter(|m| m.1 > 0.0 && fits(&m.0)).copied().collect();
    let mut left = u * mix.iter().map(|m| m.1 as f64).sum::<f64>();
    let drawn = mix.iter().find(|m| {
        left -= m.1 as f64;
        left <= 0.0
    });
    if let Some(m) = drawn.or(mix.last()) {
        return Some((m.0, of(&m.0)));
    }
    if let Some(t) = good.iter().find(|t| fits(t)) {
        return Some((*t, of(t)));
    }
    // (of the same sum the one that was worked out deepest, then the one with less to fear from a shot, then a step before a dash)
    let l = gives?.all.iter().filter(|g| g.hp + of(&g.turn) <= least + SAME);
    let key = |g: &Give| (g.fewer, of(&g.turn), slot(&g.turn) > 8);
    l.min_by(|a, b| key(a).partial_cmp(&key(b)).unwrap()).map(|g| (g.turn, g.hp + of(&g.turn)))
}

/// What fighter `x` is to play in `s`. None: not solved, or every solved turn runs into a shot and what the others give up is not known.
/// `kin`: also by a relative's answer.
#[allow(clippy::too_many_arguments)]
pub fn ask(e: &Engine, s: &State, x: usize, book: &Book, gives: Option<&GivesBook>, kin: Option<&FamilyBook>, liked: &[RawTurn], u: f64) -> Option<Laid> {
    if let Some(f) = book.find(e, s, x) {
        return Some(Laid { turn: as_it_is(&f, liked, u), hp: 0.0, depth: f.depth, of: Of::Whole, kin: Kin::Same, least: f.worth, most: Some(f.worth) });
    }
    let without_what = [(Of::WithoutShots, s.n_projectiles > 0), (Of::WithoutShotsAndFrost, s.n_areas > 0)];
    // `bare`: the position solved, `f` the answer to it; what is in the air in `s` and not in it is laid on
    let laid_on = |bare: &State, of: Of, f: &Found, liked: &[RawTurn]| {
        let g = gives.and_then(|g| g.find(e, bare, x, f.depth));
        let mut full = *bare;
        (full.projectiles, full.n_projectiles) = (s.projectiles, s.n_projectiles);
        // (a relative can lack less hp than there is lacking here, and what a shot takes hangs on that)
        for (f, real) in full.fighters.iter_mut().zip(&s.fighters) {
            (f.hp, f.power_until) = (real.hp, real.power_until);
        }
        let laid = if of == Of::WithoutShots {
            costs(e, &full, x, f.depth)
        } else {
            (full.areas, full.n_areas) = (s.areas, s.n_areas);
            costs_with_frost(e, &full, x, f.depth)
        };
        lay_on(&laid, f, g.as_ref(), liked, u)
    };
    for (of, there) in without_what {
        let bare = without(s, of == Of::WithoutShotsAndFrost);
        let Some(f) = there.then(|| book.find(e, &bare, x)).flatten() else { continue };
        if let Some((turn, hp)) = laid_on(&bare, of, &f, liked) {
            return Some(Laid { turn, hp, depth: f.depth, of, kin: Kin::Same, least: f.worth, most: Some(f.worth) });
        }
    }
    let kin = kin?;
    for (of, there) in [(Of::Whole, true)].into_iter().chain(without_what) {
        let bare = if of == Of::Whole { *s } else { without(s, of == Of::WithoutShotsAndFrost) };
        let Some(r) = there.then(|| kin.find(e, &bare, x, book)).flatten() else { continue };
        // (only turns that can be made there too are sure to hold here)
        let liked: Vec<RawTurn> = liked.iter().filter(|t| ready(&r.state, x, t)).copied().collect();
        let got = if of == Of::Whole {
            Some((as_it_is(&r.found, &liked, u), 0.0))
        } else {
            laid_on(&r.state, of, &r.found, &liked)
        };
        if let Some((turn, hp)) = got {
            let kin = if !r.ours { Kin::Theirs } else if r.settled() { Kin::OursSettled } else { Kin::Ours };
            return Some(Laid { turn, hp, depth: r.found.depth, of, kin, least: r.found.worth, most: r.most });
        }
    }
    None
}

/// What is sure about a move in just this position.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Out {
    /// it gives up this much hp or more against a best mix of the other's, whatever is attacked with, and is in no best mix of the
    /// fighter's. 0: nothing is known against it
    pub at_least: f32,
    /// over so many ticks
    pub ticks: u32,
}

/// Turns that make sure of (nearly) the most there is when they are drawn by their odds.
#[derive(Clone, PartialEq, Debug)]
pub struct Safe {
    pub mix: Vec<(RawTurn, f32)>,
    /// all of it together gives up no more than this, whatever the other does
    pub at_most: f32,
    /// over so many ticks
    pub ticks: u32,
}

/// What the store knows for sure about a position. A move that is neither out nor in the safe turns has not been looked at: a
/// relative's answer says nothing of what the fighter can do with something that it had not at hand there.
#[derive(Clone, PartialEq, Debug)]
pub struct Known {
    /// by `slot`
    pub moves: [Out; 17],
    pub safe: Option<Safe>,
    /// for each number of ticks from 1, the least and the most the fighter gets with the shots there are, as far as known
    pub worth: [[Option<f32>; 2]; TICKS],
}

impl Known {
    /// The moves (`slot`) that give up more than `hp` for sure over `ticks` ticks or more, and how much at least.
    pub fn out(&self, hp: f32, ticks: u32) -> Vec<(usize, f32)> {
        self.moves.iter().enumerate().filter(|(_, m)| m.at_least > hp && m.ticks >= ticks).map(|(i, m)| (i, m.at_least)).collect()
    }

    /// Turns with their odds that together give up no more than `hp` for sure. Empty: none known.
    pub fn safe(&self, hp: f32) -> &[(RawTurn, f32)] {
        self.safe.as_ref().filter(|s| s.at_most <= hp).map_or(&[], |s| &s.mix)
    }
}

/// What is sure about fighter `x`'s moves in `s`: from its own answer and from relatives. None: nothing.
///
/// Out of the question: a move that gives up something against a best mix of the other's is in no best mix of the fighter's. In a
/// relative where the fighter has no less at hand and the other no more, a best mix of the other's holds the fighter to that worth
/// here too, and the move to no more than it got there. So where the fighter makes sure of just that worth here, by its own answer or
/// a relative on the other side, the mix is a best one here too and the move is out. Where it makes sure of less, that mix need not be
/// a best one here, and a move that does badly against it can belong to a best mix: nothing is said then.
/// Safe: the turns of an answer that makes sure of (nearly) the most there is. A move that gives up nothing against the one best mix
/// of the other's that was found is not: 1 in 10 of those lose more than 2 hp against another one.
///
/// Shots in the air that the solved position has not: all this holds where none of them can take anything after the turns that make
/// sure of the worth, and the fighter's own shots nothing from the other; a move that they are sure to hit gives up that too. So near
/// a shot nothing is sure; what the shots most likely cost is `costs`.
pub fn known(e: &Engine, s: &State, x: usize, book: &Book, gives: &GivesBook, kin: Option<&FamilyBook>) -> Option<Known> {
    let mut out = Known { moves: [Out::default(); 17], safe: None, worth: [[None; 2]; TICKS] };
    for bare in [Some(*s), (s.n_projectiles > 0).then(|| without(s, false))].into_iter().flatten() {
        let shots = bare.n_projectiles != s.n_projectiles;
        let harm = |x: usize, ticks: u32| if shots { bounds(e, s, x, ticks) } else { Some(([0; 17], [0; 17])) };
        // by ticks: what the shots take after each of our moves at least and at most, and what ours can take from the other
        // (looked at only where something is solved)
        let made: [OnceCell<Option<([i32; 17], [i32; 17], i32)>>; TICKS + 1] = Default::default();
        let harms = |d: u32| *made[d as usize].get_or_init(|| {
            let ((least, most), other) = (harm(x, d.max(1))?, harm(1 - x, d.max(1))?.1);
            let (ours, theirs) = (*most.iter().max().unwrap(), *other.iter().max().unwrap());
            // (a shot and another hit together can kill where neither does alone, and a kill counts more than the hp it takes)
            if ours > 0 || theirs > 0 {
                let mut hit = bare;
                hit.fighters[x].hp -= ours;
                hit.fighters[1 - x].hp -= theirs;
                if window(e).can_die(&hit, d.max(1)) {
                    return None;
                }
            }
            Some((least, most, theirs))
        });
        let near: Vec<[Vec<(f32, State)>; 2]> = (0..=TICKS as u32).map(|d| if d == 0 { Default::default() } else { kin.map_or_else(Default::default, |k| k.states(e, &bare, x, d)) }).collect();
        // what is made sure of over `d` ticks, and with which turns; the most there is
        let own = book.find(e, &bare, x);
        let floor = |d: u32| -> Option<(f32, Vec<(RawTurn, f32)>)> {
            if near[d as usize][0].is_empty() && own.as_ref().is_none_or(|f| f.depth != d) {
                return None;
            }
            let (_, most, _) = harms(d)?;
            let mine = own.iter().filter(|f| f.depth == d).map(|f| (f.worth, f.mix.clone()));
            // (without its turns: the worst of all moves)
            let low = near[d as usize][0].iter().map(|(v, s)| (*v, book.find(e, s, x).filter(|f| f.depth == d).map_or(Vec::new(), |f| f.mix)));
            let loses = |mix: &[(RawTurn, f32)]| {
                let all: f32 = mix.iter().map(|m| m.1).sum();
                if mix.is_empty() { *most.iter().max().unwrap() as f32 } else { mix.iter().map(|m| m.1 * most[slot(&m.0)] as f32).sum::<f32>() / all }
            };
            mine.chain(low).map(|(v, mix)| (v - loses(&mix), mix)).max_by(|a, b| a.0.total_cmp(&b.0))
        };
        let floors: Vec<_> = (0..=TICKS as u32).map(|d| if d == 0 { None } else { floor(d) }).collect();
        for d in 1..=TICKS {
            let mine = own.iter().filter(|f| f.depth == d as u32).map(|f| f.worth);
            let high = mine.chain(near[d][1].iter().map(|h| h.0)).fold(f32::INFINITY, f32::min);
            let Some((low, mix)) = &floors[d] else { continue };
            let Some((_, _, theirs)) = harms(d as u32) else { continue };
            let (low, high) = (*low, high + theirs as f32);
            let w = &mut out.worth[d - 1];
            w[0] = Some(w[0].map_or(low, |v: f32| v.max(low)));
            if high.is_infinite() {
                continue;
            }
            w[1] = Some(w[1].map_or(high, |v: f32| v.min(high)));
            // (of those that give up nothing the one over the most ticks)
            let safe = Safe { mix: mix.clone(), at_most: (high - low).max(0.0), ticks: d as u32 };
            let room = |s: &Safe| if s.at_most <= SAME { 0.0 } else { s.at_most };
            if !mix.is_empty() && d as u32 >= *book.depths().start() && out.safe.as_ref().is_none_or(|a| room(&safe) <= room(a)) {
                out.safe = Some(safe);
            }
        }
        // what the moves get at most
        let mut price = |bare: &State, d: u32, own_worth: Option<f32>| {
            let Some(g) = gives.find(e, bare, x, d) else { return };
            for g in &g.all {
                let r = d - g.fewer.min(d);
                let Some(Some((low, _))) = floors.get(r as usize) else { continue };
                let Some((least, _, theirs)) = harms(r) else { continue };
                // its worth over the ticks the move was priced for
                let worth = own_worth.filter(|_| g.fewer == 0).or_else(|| kin.and_then(|k| k.limits(e, bare, x, r, true)[1]));
                let Some(worth) = worth else { continue };
                if worth + theirs as f32 - low > SAME {
                    continue;
                }
                let hp = g.hp - (worth - low).max(0.0) + least[slot(&g.turn)] as f32 - SAME;
                let m = &mut out.moves[slot(&g.turn)];
                if hp > m.at_least {
                    (m.at_least, m.ticks) = (hp, r);
                }
            }
        };
        for d in book.depths().rev() {
            if let Some(f) = own.as_ref().filter(|f| f.depth == d) {
                price(&bare, d, Some(f.worth));
            }
            for (v, s) in &near[d as usize][1] {
                price(s, d, Some(*v));
            }
        }
        // the position's own answer: also over the ticks its worth is not known for, a move gives up what it was priced at
        let Some(f) = &own else { continue };
        for g in gives.find(e, &bare, x, f.depth).iter().flat_map(|g| &g.all) {
            let (r, m) = (f.depth - g.fewer.min(f.depth), &mut out.moves[slot(&g.turn)]);
            let Some((least, most, 0)) = harms(r) else { continue };
            if most.iter().any(|h| *h > 0) {
                continue;
            }
            let hp = g.hp - SAME + least[slot(&g.turn)] as f32;
            if hp > m.at_least {
                (m.at_least, m.ticks) = (hp, r);
            }
        }
    }
    let any = out.worth.iter().flatten().any(Option::is_some) || out.moves.iter().any(|m| m.at_least > 0.0);
    any.then_some(out)
}

/// The turn of an answer to the position as it is.
fn as_it_is(f: &Found, liked: &[RawTurn], u: f64) -> RawTurn {
    match f.choice() {
        Choice::Drawn => f.draw(u),
        Choice::Among(l) => *liked.iter().find(|t| l.contains(t)).unwrap_or(&f.draw(u)),
        Choice::Free { .. } => liked.first().copied().unwrap_or(f.draw(u)),
    }
}

/// The keys of both fighters over `depth` ticks and the answers to keep under them.
pub fn both(win: &Window, s: &State, all: [&Gives; 2]) -> [Option<(u128, Answer)>; 2] {
    [0, 1].map(|x| {
        let (key, sym) = win.key(s, x, all[x].depth);
        Some((key, all[x].answer(s.fighters[x].pos, sym)?))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solved::Equals;

    fn found(mix: Vec<(RawTurn, f32)>) -> Found {
        Found { depth: 5, worth: 2.0, mix, equals: Equals::Unknown, hint: None }
    }

    /// Two fighters in a row, a shot of the second on its way along it.
    fn under_fire() -> (Engine, State) {
        let e = Engine::shipped("arena-21");
        let gun = e.rules.attack_index("ranged").unwrap();
        for seed in 0..200 {
            let mut s = e.new_match(seed);
            for _ in 0..60 {
                let (a, b) = (s.fighters[0].pos, s.fighters[1].pos);
                let c = costs(&e, &s, 0, 5);
                if c[0] > 0 && c.iter().any(|c| *c == 0) {
                    return (e, s);
                }
                let to = |a: P, b: P| (0..8u8).min_by_key(|d| {
                    let v = victris_engine::geom::DIR_VEC[*d as usize];
                    (a[0] + v[0] - b[0]).abs() + (a[1] + v[1] - b[1]).abs()
                }).unwrap();
                e.step(&mut s, &[RawTurn::step(to(a, b)), RawTurn::IDLE.with_attack(gun, a)]);
            }
        }
        panic!("nobody was shot at");
    }

    #[test]
    fn the_least_sum_is_played() {
        let (e, s) = under_fire();
        let c = costs(&e, &s, 0, 5);
        let turn = |m: usize| if m == 0 { RawTurn::IDLE } else if m < 9 { RawTurn::step(m as u8 - 1) } else { RawTurn::dash(m as u8 - 9) };
        let free = c.iter().position(|c| *c == 0).unwrap();
        let hit = 0;
        // the one solved turn runs into the shot: without the numbers there is no answer
        let one = found(vec![(turn(hit), 1.0)]);
        assert_eq!(lay_on(&c, &one, None, &[], 0.5), None);
        // also where nothing is at stake and nobody looked at the other turns: only what the search likes is played then
        let quiet = Found { worth: 0.0, ..one.clone() };
        assert_eq!(quiet.choice(), Choice::Free { known: false });
        assert_eq!(lay_on(&c, &quiet, None, &[], 0.5), None);
        assert_eq!(lay_on(&c, &quiet, None, &[turn(hit), turn(free)], 0.5), Some((turn(free), 0.0)));
        // with them the next best is played, unless it gives up more than the shot costs
        let with = |hp: f32| Gives { depth: 5, worth: 2.0, all: vec![Give { turn: turn(hit), hp: 0.0, fewer: 0 }, Give { turn: turn(free), hp, fewer: 1 }] };
        let l = lay_on(&c, &one, Some(&with(1.5)), &[], 0.5).unwrap();
        assert_eq!(l, (turn(free), 1.5));
        let l = lay_on(&c, &one, Some(&with(c[hit] as f32 + 1.0)), &[], 0.5).unwrap();
        assert_eq!(l, (turn(hit), c[hit] as f32));
        // of a mix what no shot costs anything is drawn
        let two = found(vec![(turn(hit), 0.7), (turn(free), 0.3)]);
        for u in [0.0, 0.5, 0.999] {
            assert_eq!(lay_on(&c, &two, None, &[], u).unwrap().0, turn(free));
        }
    }

    /// A position between two solved ones: what the better one's moves give up rules moves out as far as the worths leave no room.
    #[test]
    fn what_is_sure_between_two_solved_positions() {
        use crate::family::{members, write, Members};
        let e = Engine::shipped("arena-21");
        let win = Window::new(&e);
        let mut s = e.new_match(3);
        let c = e.map.center;
        (s.fighters[0].pos, s.fighters[1].pos) = ([c[0] + 1, c[1]], [c[0] - 2, c[1] + 2]);
        let gun = |ours: i32, theirs: i32| {
            let mut t = s;
            let a = e.rules.attack_index("ranged").unwrap() as usize;
            (t.fighters[0].cd_attack[a], t.fighters[1].cd_attack[a]) = (ours, theirs);
            t
        };
        // our gun is ready later in the first and theirs later in the second; here both are
        let (low, high, here) = (gun(3, 0), gun(0, 3), gun(0, 0));
        let dir = std::env::temp_dir().join(format!("known-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (mut all, mut answers) = (Members::new(), Vec::new());
        for (s, v) in [(&low, 1.0), (&high, 4.0)] {
            all.extend(members(&win, s, 0, 5, v));
            let (k, sym) = win.key(s, 0, 5);
            answers.push((k, Answer::of(5, v as f64, &[(RawTurn::step(2), 1.0)], s.fighters[0].pos, sym).unwrap()));
        }
        answers.sort_by_key(|a| a.0);
        write(&dir.join("f"), &all).unwrap();
        all.values_mut().for_each(|v| *v = 4.0 * v.signum());
        write(&dir.join("l"), &all).unwrap();
        Store::write_all(&dir.join("s"), answers.iter().map(|(k, a)| (*k, a))).unwrap();
        let give = |turn: RawTurn, hp: f32| Give { turn, hp, fewer: 0 };
        let g = Gives { depth: 5, worth: 4.0, all: vec![give(RawTurn::step(2), 0.0), give(RawTurn::step(3), 2.0), give(RawTurn::step(4), 9.0)] };
        let (k, sym) = win.key(&high, 0, 5);
        let a = g.answer(high.fighters[0].pos, sym).unwrap();
        Store::write_all(&dir.join("g"), [(k, &a)].into_iter()).unwrap();
        let (book, gives, kin) = (Book::open(dir.join("s"), 5, 7).unwrap(), GivesBook::open(dir.join("g")).unwrap(), FamilyBook::open(dir.join("f")).unwrap());
        let level = FamilyBook::open(dir.join("l")).unwrap();
        let k = known(&e, &here, 0, &book, &gives, Some(&kin)).unwrap();
        assert_eq!(k.worth[4], [Some(1.0), Some(4.0)]);
        // (between 1 and 4 the other's best mix there need not be one here: nothing is out)
        assert_eq!(k.out(0.5, 5), vec![]);
        assert_eq!((k.safe(0.5), k.safe(3.0)), (&[][..], &[(RawTurn::step(2), 1.0)][..]));
        // worth the same on both sides
        let k = known(&e, &here, 0, &book, &gives, Some(&level)).unwrap();
        assert_eq!(k.worth[4], [Some(4.0), Some(4.0)]);
        let out = k.out(0.5, 5);
        assert!(out.len() == 2 && out[0].0 == 4 && out[1].0 == 5 && (out[1].1 - (9.0 - SAME)).abs() < 0.01, "{out:?}");
        assert_eq!(k.safe(0.5), &[(RawTurn::step(2), 1.0)]);
        // in the better one its own answer says all; in the worse one nothing rules anything out but the better one
        let k = known(&e, &high, 0, &book, &gives, Some(&kin)).unwrap();
        assert_eq!(k.out(0.5, 5).iter().map(|m| m.0).collect::<Vec<_>>(), vec![4, 5]);
        assert_eq!(k.safe(0.5).len(), 1);
        assert_eq!(known(&e, &low, 0, &book, &gives, None).unwrap().out(0.5, 1), vec![]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_numbers_come_back_from_a_store() {
        let e = Engine::shipped("arena-21");
        let mut s = e.new_match(3);
        // (at the start the two stand mirrored and share a key)
        let c = e.map.center;
        (s.fighters[0].pos, s.fighters[1].pos, s.fighters[0].hp) = ([c[0] + 1, c[1]], [c[0] - 2, c[1] + 2], 60);
        let win = Window::new(&e);
        let g = |x: usize| Gives {
            depth: 7,
            worth: 1.0,
            all: (0..17usize).map(|m| Give { turn: if m == 0 { RawTurn::IDLE } else if m < 9 { RawTurn::step(m as u8 - 1) } else { RawTurn::dash(m as u8 - 9) }, hp: (m * (x + 1)) as f32 * 0.37, fewer: (m % 4) as u32 }).collect(),
        };
        let path = std::env::temp_dir().join(format!("laidon-{}.gives", std::process::id()));
        let mut all: Vec<(u128, Answer)> = both(&win, &s, [&g(0), &g(1)]).into_iter().flatten().collect();
        all.sort_by_key(|a| a.0);
        assert!(all[0].0 != all[1].0);
        Store::write_all(&path, all.iter().map(|(k, a)| (*k, a))).unwrap();
        let book = GivesBook::open(&path).unwrap();
        for x in 0..2 {
            let got = book.find(&e, &s, x, 7).unwrap();
            // (of 17 the worst is left out)
            let mut want = g(x);
            want.all.truncate(16);
            assert_eq!(got.all.len(), 16);
            for (a, b) in got.all.iter().zip(&want.all) {
                assert_eq!((a.turn, a.fewer), (b.turn, b.fewer));
                assert!((a.hp - b.hp).abs() < 0.0051);
            }
        }
        assert!(book.find(&e, &s, 0, 6).is_none());
        let _ = std::fs::remove_file(&path);
    }
}
