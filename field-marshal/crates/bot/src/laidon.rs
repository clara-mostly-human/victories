//! What to play where shots are in the air, from an answer solved without them (Mike, Dec 22 2026: positions are solved and
//! stored without shots, and a mask lays the shots on top).
//!
//!     let book = Book::open("solved.store", 5, 7)?;              // the answers
//!     let gives = GivesBook::open("solved.store.gives")?;        // what every move gives up beside each answer
//!     if let Some(l) = laidon::ask(&engine, &believed, seat, &book, Some(&gives), &[], u) { l.turn }   // u in 0..1
//!
//! THE RULE: the position as it is, where the store has it. Else the position without its shots: each move has what it gives up there
//! (`grow3 --values`) plus what the shots cost it (`shotmask::costs`), and the least sum is played. Of the solved turns that come to
//! that least sum one is drawn by its odds, so that a mix stays one. Where that is not in the store either and frost is in the air,
//! the position without both, the frost laid on like the shots (`shotmask::costs_with_frost`).
//!
//! An answer from before `--values` only says which turns are best. Then one of these is played if no shot costs it anything; else
//! there is no answer here (None), and the search decides.
//!
//! The numbers are in a store file of their own beside the answers, under the same keys (`Gives::answer`), made by `givesadd`.
//! As with `solved`: pass what the seat believes, with the opponent in sight.

use crate::shotmask::{costs, costs_with_frost, slot};
use crate::solved::{Book, Choice, Found};
use crate::store::{pack, unpack, Answer, Store, Sure, Sym, Table, MOVES, PARTS};
use crate::window::Window;
use crate::worked::{given, gives};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, RwLock};
use std::time::{Instant, SystemTime};
use victris_engine::geom::P;
use victris_engine::turn::RawTurn;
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

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Laid {
    pub turn: RawTurn,
    /// the hp it gives up, by the answer and the shots together
    pub hp: f32,
    /// ticks solved
    pub depth: u32,
    pub of: Of,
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
        Choice::Free { .. } => liked.iter().copied().chain((0..8).flat_map(|d| [RawTurn::step(d), RawTurn::dash(d)])).chain([RawTurn::IDLE]).collect(),
    };
    let solved = f.mix.iter().map(|m| m.0).chain(good.iter().copied()).map(|t| of(&t)).fold(f32::INFINITY, f32::min);
    let beside = gives.map_or(&[][..], |g| &g.all).iter().map(|g| g.hp + of(&g.turn)).fold(f32::INFINITY, f32::min);
    let least = solved.min(beside);
    if gives.is_none() && !matches!(choice, Choice::Free { .. }) && least > SAME {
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
    // (of the same sum the one that was worked out deepest, then the one with less to fear from a shot)
    let l = gives?.all.iter().filter(|g| g.hp + of(&g.turn) <= least + SAME);
    l.min_by(|a, b| (a.fewer, of(&a.turn)).partial_cmp(&(b.fewer, of(&b.turn))).unwrap()).map(|g| (g.turn, g.hp + of(&g.turn)))
}

/// What fighter `x` is to play in `s`. None: not solved, or every solved turn runs into a shot and what the others give up is not known.
pub fn ask(e: &Engine, s: &State, x: usize, book: &Book, gives: Option<&GivesBook>, liked: &[RawTurn], u: f64) -> Option<Laid> {
    if let Some(f) = book.find(e, s, x) {
        let turn = match f.choice() {
            Choice::Drawn => f.draw(u),
            Choice::Among(l) => *liked.iter().find(|t| l.contains(t)).unwrap_or(&f.draw(u)),
            Choice::Free { .. } => liked.first().copied().unwrap_or(f.draw(u)),
        };
        return Some(Laid { turn, hp: 0.0, depth: f.depth, of: Of::Whole });
    }
    for (of, there) in [(Of::WithoutShots, s.n_projectiles > 0), (Of::WithoutShotsAndFrost, s.n_areas > 0)] {
        let bare = without(s, of == Of::WithoutShotsAndFrost);
        let Some(f) = there.then(|| book.find(e, &bare, x)).flatten() else { continue };
        let g = gives.and_then(|g| g.find(e, &bare, x, f.depth));
        let laid = if of == Of::WithoutShots { costs(e, s, x, f.depth) } else { costs_with_frost(e, s, x, f.depth) };
        if let Some((turn, hp)) = lay_on(&laid, &f, g.as_ref(), liked, u) {
            return Some(Laid { turn, hp, depth: f.depth, of });
        }
    }
    None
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
