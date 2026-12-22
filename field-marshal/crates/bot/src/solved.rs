//! Looking a position up among the solved ones: "what is the best move for this position?"
//!
//! Needs `store.rs`, `window.rs` and `flight.rs` beside it and nothing else, so that any program
//! can use the store the bot plays from:
//!
//!     let book = Book::open("solved.store", 5, 7)?;             // once, shared by all threads
//!     if let Some(f) = book.find(&engine, &believed, seat) {    // opponent in sight
//!         let turn = f.draw(u);                                 // u in 0..1
//!     }
//!
//! THE KEY: `Window::key(state, seat, ticks)`. Has to match: everything that can still matter in
//! those ticks (where the two can get to and what stands there, timers that run out in time,
//! shots and frost that can arrive, pads that can be reached, zone and map edge if they can be
//! met, exact hp only near death or full). Folded together: the 8 mirror images and turns of the
//! map, the tick, ids, match seed, and whatever cannot matter in time. Each depth and each seat
//! has a key of its own.
//!
//! Most answers were solved for hp alone. Where a fighter can die within the ticks they are not
//! given out (`Window::can_die`): a kill is to count as winning, and those are solved again with
//! that rule (`store::Answer::kill`).
//!
//! It is read from what the seat believes: pass the tracker's belief, never the true state.
//! The answer knows where both stand, so it is no answer for an opponent out of sight.

use crate::store::{Answer, Store, Sure, Sym, Table};
use crate::window::{Keys, Window};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Instant, SystemTime};
use victris_engine::geom::{DIR_VEC, P};
use victris_engine::turn::{AttackIn, DirIn, RawTurn, TargetIn};
use victris_engine::{Engine, State};

/// Seconds between two looks at whether the file on disk has been replaced by a newer one.
const LOOK_AGAIN: u64 = 5;

/// What is known of turns that are exactly as good as the solved ones.
#[derive(Clone, Debug, PartialEq)]
pub enum Equals {
    /// nobody has looked; the solver keeps the first best turn it finds, so an answer that is one
    /// turn and worth nothing often only says that nothing is at stake
    Unknown,
    /// these make sure of the worth by themselves (none: only the mix is right)
    These(Vec<RawTurn>),
    /// every turn does: nothing is at stake in these ticks
    All,
}

#[derive(Clone, Debug)]
pub struct Found {
    /// ticks solved
    pub depth: u32,
    /// change of the seat's hp lead over those ticks when both play best
    pub worth: f32,
    /// the solved turns with their odds (they add up to 1 but for rounding)
    pub mix: Vec<(RawTurn, f32)>,
    pub equals: Equals,
    /// where `equals` is not known: what a shallower answer says, and of how many ticks
    pub hint: Option<(u32, Equals)>,
}

/// What an answer leaves to the one who plays it.
#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    /// nothing: a turn of `mix`, by its odds (`Found::draw`)
    Drawn,
    /// each of these turns is exactly as good
    Among(Vec<RawTurn>),
    /// nothing is at stake in the ticks solved, every turn does. `known` false: only one such turn
    /// has been found and nobody has looked at the others
    Free { known: bool },
}

impl Found {
    pub fn choice(&self) -> Choice {
        let one = self.mix.len() == 1;
        let nothing = self.worth.abs() < 0.005 && one;
        match (&self.equals, &self.hint) {
            (Equals::These(l), _) if l.is_empty() || l.len() == 1 && one => Choice::Drawn,
            (Equals::These(l), _) => {
                let mut l = l.clone();
                if one && !l.contains(&self.mix[0].0) {
                    l.push(self.mix[0].0);
                }
                Choice::Among(l)
            }
            (Equals::All, _) => Choice::Free { known: true },
            // (worth nothing over 7 ticks, and which turns lose nothing over 5 or 6 is known)
            (Equals::Unknown, Some((_, Equals::These(l)))) if nothing && !l.is_empty() => Choice::Among(l.clone()),
            (Equals::Unknown, hint) if nothing => Choice::Free { known: hint.is_some() },
            (Equals::Unknown, _) => Choice::Drawn,
        }
    }

    /// The turn to play for a number `u` in 0..1.
    pub fn draw(&self, u: f64) -> RawTurn {
        let mut left = u * self.mix.iter().map(|m| m.1 as f64).sum::<f64>();
        for (t, p) in &self.mix {
            left -= *p as f64;
            if left <= 0.0 {
                return *t;
            }
        }
        self.mix.last().map_or(RawTurn::IDLE, |m| m.0)
    }
}

/// The turn as it is sent from `o`: to the solver an attack at the very tile the fighter steps to is
/// none at all (the engine refuses it and the weapon stays ready), so it is left out.
fn sent(t: RawTurn, o: P) -> RawTurn {
    let end = match (t.dash, t.mv) {
        (DirIn::None, DirIn::Dir(d)) => [o[0] + DIR_VEC[d as usize][0], o[1] + DIR_VEC[d as usize][1]],
        _ => o,
    };
    match t.attack {
        AttackIn::Named { target: TargetIn::Tile(p), .. } if p == end => RawTurn { attack: AttackIn::None, ..t },
        _ => t,
    }
}

struct Open {
    store: Store,
    /// where its answers are, in memory
    table: Table,
    /// the file's time and size when it was opened
    of: Option<(SystemTime, u64)>,
}

/// A `Book` as it was when `Book::view` was called. Asking it touches nothing that another thread
/// writes, and a position that is not in the store is told from memory alone.
#[derive(Clone)]
pub struct View<'a> {
    win: &'static Window<'static>,
    open: Arc<Open>,
    least: u32,
    most: u32,
    left_out: &'a AtomicU64,
}

impl View<'_> {
    /// The deepest answer for each fighter in `s`.
    #[inline]
    pub fn find_both(&self, s: &State) -> [Option<Found>; 2] {
        let k = self.win.keys(s, self.least, self.most);
        let n = (k.most - k.least + 1) as usize;
        if !k.of[..n].iter().any(|k| self.open.table.may(k[0].0) | self.open.table.may(k[1].0)) {
            return [None, None];
        }
        [0, 1].map(|x| self.answer(&k, s, x))
    }

    /// The deepest answer for fighter `x`.
    pub fn find(&self, s: &State, x: usize) -> Option<Found> {
        self.answer(&self.win.keys(s, self.least, self.most), s, x)
    }

    fn answer(&self, k: &Keys, s: &State, x: usize) -> Option<Found> {
        let o: P = s.fighters[x].pos;
        let at = |d: u32| -> Option<(Answer, Sym)> {
            let i = (d - k.least) as usize;
            let (key, sym) = k.of[i][x];
            if !self.open.table.may(key) {
                return None;
            }
            let a = self.open.store.get_at(&self.open.table, key)?;
            if !a.kill && k.dies[i] {
                self.left_out.fetch_add(1, Relaxed);
                return None;
            }
            a.moves.iter().any(|m| m.1 > 0.0).then_some((a, sym))
        };
        let equals = |a: &Answer, sym: Sym| match a.sure {
            Sure::Unknown => Equals::Unknown,
            Sure::Listed => Equals::These(a.equals(o, sym).into_iter().map(|t| sent(t, o)).collect()),
            Sure::All => Equals::All,
        };
        let (d, (a, sym)) = (k.least..=k.most).rev().find_map(|d| Some((d, at(d)?)))?;
        let hint = match a.sure {
            Sure::Unknown => (k.least..d).rev().filter_map(at).find(|h| h.0.sure != Sure::Unknown).map(|(h, sym)| (h.depth as u32, equals(&h, sym))),
            _ => None,
        };
        Some(Found { depth: a.depth as u32, worth: a.worth, mix: a.mix(o, sym).into_iter().map(|m| (sent(m.0, o), m.1)).collect(), equals: equals(&a, sym), hint })
    }
}

/// An open store. Safe to share between threads; a file that is replaced on disk (`storeadd`
/// moves the new one into place) is taken up within seconds.
pub struct Book {
    path: PathBuf,
    least: u32,
    most: u32,
    open: Arc<RwLock<Arc<Open>>>,
    start: Instant,
    looked: AtomicU64,
    /// answers held but not given out, because one can die and hp alone counted
    pub left_out: AtomicU64,
}

fn mark(path: &Path) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

fn load(path: &Path) -> std::io::Result<Open> {
    let of = mark(path);
    let store = Store::open(path)?;
    Ok(Open { table: store.table()?, store, of })
}

/// The window of an engine's map and rules, made once.
fn window(e: &Engine) -> &'static Window<'static> {
    type Kept = (String, String, bool, &'static Window<'static>);
    static ALL: Mutex<Vec<Kept>> = Mutex::new(Vec::new());
    let mut all = ALL.lock().unwrap_or_else(|p| p.into_inner());
    if let Some(k) = all.iter().find(|k| k.0 == e.map.name && k.1 == e.rules.hash && k.2 == e.rules.legacy_pickups) {
        return k.3;
    }
    let kept: &'static Engine = Box::leak(Box::new(e.clone()));
    let w: &'static Window<'static> = Box::leak(Box::new(Window::new(kept)));
    all.push((e.map.name.clone(), e.rules.hash.clone(), e.rules.legacy_pickups, w));
    w
}

impl Book {
    /// `least` to `most`: the depths looked for, the deepest first.
    pub fn open(path: impl AsRef<Path>, least: u32, most: u32) -> std::io::Result<Book> {
        let path = path.as_ref().to_path_buf();
        Ok(Book { open: Arc::new(RwLock::new(Arc::new(load(&path)?))), path, least: least.max(1), most, start: Instant::now(), looked: AtomicU64::new(0), left_out: AtomicU64::new(0) })
    }

    /// Records in the file.
    pub fn len(&self) -> usize {
        self.open.read().unwrap_or_else(|p| p.into_inner()).store.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Takes a file that has replaced the one that is open. The new one is read by a thread of its
    /// own: until that is done (a tenth of a second) the old one answers.
    fn look_again(&self) {
        let now = self.start.elapsed().as_secs();
        let last = self.looked.load(Relaxed);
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
                let old = std::mem::replace(&mut *open.write().unwrap_or_else(|p| p.into_inner()), Arc::new(new));
                drop(old);
            }
        });
    }

    /// The store as it is now, for the map and rules of `e`: to be taken once a move, then asked
    /// for any number of positions by any number of threads.
    pub fn view(&self, e: &Engine) -> View<'_> {
        self.look_again();
        View { win: window(e), open: self.open.read().unwrap_or_else(|p| p.into_inner()).clone(), least: self.least, most: self.most, left_out: &self.left_out }
    }

    /// The deepest answer for fighter `x` (0 or 1) in `s`. None: not solved yet.
    pub fn find(&self, e: &Engine, s: &State, x: usize) -> Option<Found> {
        self.view(e).find(s, x)
    }

    /// `find` for both fighters.
    pub fn find_both(&self, e: &Engine, s: &State) -> [Option<Found>; 2] {
        self.view(e).find_both(s)
    }

    /// The position's name in the store for each depth looked for, the deepest first: for a list
    /// of misses that counts how often each comes back.
    pub fn keys(&self, e: &Engine, s: &State, x: usize) -> Vec<(u32, u128)> {
        let win = window(e);
        (self.least..=self.most).rev().map(|d| (d, win.key(s, x, d).0)).collect()
    }
}
