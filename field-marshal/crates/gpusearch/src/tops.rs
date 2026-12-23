//! What several trees of one position tell each other (`twin.rs`, `many.rs`): the lines and results of the turns at the positions that most lines go through, from the root on.
//!
//! There is one sum for each such turn, on a board. A tree that comes by adds what it has more than when it last came, and takes over what the sum is then. So all choose
//! by the lines of all, no line counts twice, and none that a turn once had is ever taken from it. Neither waits for the other, but where lines are counted (`in_step`).

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Instant;
use victris_engine::{Engine, RawTurn, State};

use crate::clock;
use crate::tree::GAct;

/// How often in a search a tree comes by the board (`apart` seconds are between two times at least), and which positions it puts there: those with this part of the root's lines, and so many at least.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TopsHow {
    pub times: u32,
    pub apart: f64,
    pub part: f32,
    pub least: u32,
    pub most: usize,
}
impl Default for TopsHow {
    fn default() -> TopsHow { TopsHow { times: 24, apart: 0.008, part: 0.004, least: 256, most: 512 } }
}

type Sum = (i64, f64);
type Pair = [u32; 2];
struct Place {
    /// the place before it, and the pair of turns that leads here from there
    up: Option<(usize, Pair)>,
    /// (with the shares they have where they were seen first)
    codes: [Vec<(u32, f32)>; 2],
    turns: [Vec<Sum>; 2],
    all: Sum,
}
#[derive(Default)]
struct Board {
    places: Vec<Place>,
    known: HashMap<(usize, Pair), usize>,
    /// how far each tree is where they go in step, and who takes no part any more
    at: Vec<u32>,
    gone: Vec<bool>,
}
/// Where a tree has a place of the board, and what it had there when it last came by.
#[derive(Default)]
struct Had {
    turns: [Vec<(u32, f32)>; 2],
    all: (u32, f32),
}

/// A tree as the board sees it. No line may go through it meanwhile but for those that have their results still to come.
pub(crate) trait Tree {
    fn top(&self) -> u32;
    /// Where turns of these places in the lists of `node` lead, if there are lists there too.
    fn next(&mut self, node: u32, i: usize, j: usize) -> Option<u32>;
    /// The lines and the sum of a position, and its lists.
    fn numbers(&mut self, node: u32) -> (&mut u32, &mut f32, [&mut [GAct]; 2]);
    /// Turns that only the other tree has at the root go to the end of its lists, as many as there is room for.
    fn add_turns(&mut self, x: usize, more: &[(u32, f32)]);
    /// Its numbers were changed.
    fn changed(&mut self, _node: u32) {}
}

/// One tree's part in it.
pub struct Tops {
    pub how: TopsHow,
    side: usize,
    board: Arc<(Mutex<Board>, Condvar)>,
    had: Vec<Had>,
    /// the next time that it comes by, by the clock or by its lines, and how long it is from one to the next
    next: Option<Instant>,
    every: f64,
    next_line: u32,
    lines: u32,
    in_step: bool,
    /// times it came by, places it found there in its own tree the last time, and seconds that took
    pub times: u32,
    pub places: u32,
    pub took: f64,
}

impl Tops {
    pub fn both(how: TopsHow) -> [Tops; 2] {
        let mut two = Tops::among(how, 2).into_iter();
        [(); 2].map(|_| two.next().expect("two of them"))
    }
    /// The parts of so many trees.
    pub fn among(how: TopsHow, trees: usize) -> Vec<Tops> {
        let board = Arc::new((Mutex::new(Board { at: vec![0; trees], gone: vec![false; trees], ..Board::default() }), Condvar::new()));
        (0..trees).map(|side| Tops { how, side, board: board.clone(), had: Vec::new(), next: None, every: 0.0, next_line: u32::MAX, lines: 0, in_step: false, times: 0, places: 0, took: 0.0 }).collect()
    }
    fn board(&self) -> MutexGuard<'_, Board> { self.board.0.lock().unwrap_or_else(|e| e.into_inner()) }

    /// A search begins: until `until`, or for `lines` of its own from `from` on. With `in_step` both come by at the same parts of their lines, and wait for each other.
    pub fn begin(&mut self, from: u32, lines: u32, until: Option<Instant>, in_step: bool) {
        let times = self.how.times.max(1);
        (self.next, self.next_line, self.in_step) = (None, u32::MAX, in_step);
        if let Some(u) = until {
            self.every = u.saturating_duration_since(clock::now()).as_secs_f64() / times as f64;
            self.every = self.every.max(self.how.apart);
            self.next = Some(clock::now() + std::time::Duration::from_secs_f64(self.every));
        } else if lines != u32::MAX {
            self.lines = (lines / times).max(1);
            self.next_line = from.saturating_add(self.lines);
        }
    }
    /// Before they begin: none is ahead of the others, and all take part.
    pub fn line_up(&mut self) {
        let mut b = self.board();
        b.at.fill(0);
        b.gone.fill(false);
    }
    /// Whether it is time to come by.
    pub(crate) fn due(&self, lines: u32) -> bool { lines >= self.next_line || self.next.is_some_and(|t| clock::now() >= t) }
    pub(crate) fn come(&mut self, t: &mut impl Tree, lines: u32) {
        let t0 = clock::now();
        if self.in_step { self.step(); }
        self.tell(t);
        if self.in_step {
            // (what the other one adds only now it hears of too)
            self.step();
            self.tell(t);
        }
        if self.next.is_some() { self.next = Some(clock::now() + std::time::Duration::from_secs_f64(self.every)); }
        while self.next_line <= lines { self.next_line = self.next_line.saturating_add(self.lines); }
        self.took += clock::since(t0);
    }
    /// Waits until the others are as far.
    fn step(&mut self) {
        let side = self.side;
        let mut b = self.board();
        b.at[side] += 1;
        let at = b.at[side];
        self.board.1.notify_all();
        while (0..b.at.len()).any(|o| o != side && !b.gone[o] && b.at[o] < at) { b = self.board.1.wait(b).unwrap_or_else(|e| e.into_inner()); }
    }
    /// The search is over for this tree: nobody waits for it, and the last lines of it are told.
    pub(crate) fn end(&mut self, t: &mut impl Tree) {
        self.tell(t);
        self.leave();
    }

    /// It takes no part any more, and nobody waits for it.
    pub(crate) fn leave(&mut self) {
        (self.next, self.next_line) = (None, u32::MAX);
        let side = self.side;
        self.board().gone[side] = true;
        self.board.1.notify_all();
    }

    /// All trees go on from where this pair of turns leads, or (None) nothing is on the board any more.
    pub fn go(all: &mut [&mut Tops], turns: Option<[RawTurn; 2]>) -> bool {
        let codes = turns.and_then(|t| Some([t[0].pack()?, t[1].pack()?]));
        let Some(board) = all.first().map(|t| t.board.clone()) else { return false };
        let mut board = board.0.lock().unwrap_or_else(|e| e.into_inner());
        let root = codes.and_then(|c| board.known.get(&(0, c)).copied());
        let old = std::mem::take(&mut board.places);
        let mut to = vec![usize::MAX; old.len()];
        let mut places: Vec<Place> = Vec::new();
        let mut known = HashMap::new();
        let mut had: Vec<Vec<Had>> = all.iter().map(|_| Vec::new()).collect();
        let mut was: Vec<Vec<Had>> = all.iter_mut().map(|t| std::mem::take(&mut t.had)).collect();
        // (one comes after the one that it was found from)
        for (k, mut p) in old.into_iter().enumerate() {
            p.up = match p.up {
                _ if Some(k) == root => None,
                Some((of, pair)) if to[of] != usize::MAX => Some((to[of], pair)),
                _ => continue,
            };
            to[k] = places.len();
            if let Some(up) = p.up { known.insert(up, places.len()); }
            places.push(p);
            for (had, was) in had.iter_mut().zip(&mut was) { had.push(was.get_mut(k).map_or_else(Had::default, std::mem::take)); }
        }
        for (t, had) in all.iter_mut().zip(had) { t.had = had; }
        let trees = board.at.len();
        *board = Board { places, known, at: vec![0; trees], gone: vec![false; trees] };
        root.is_some()
    }
    /// Where the position after this pair of the root's turns is on the board: the lines and results it has there, and what of them this tree had when it last came by.
    pub(crate) fn after(&self, pair: [u32; 2]) -> Option<(i64, f64, u32, f32)> {
        let b = self.board();
        let k = *b.known.get(&(0, pair))?;
        let (n, w) = b.places[k].all;
        let had = self.had.get(k).map_or((0, 0.0), |h| h.all);
        Some((n, w, had.0, had.1))
    }
    /// This tree was planted anew: nothing in it is on the board yet.
    pub fn anew(&mut self) { self.had.clear(); }

    fn tell(&mut self, t: &mut impl Tree) {
        let how = self.how;
        let board = self.board.clone();
        let mut b = board.0.lock().unwrap_or_else(|e| e.into_inner());
        let b = &mut *b;
        self.times += 1;
        self.places = 0;
        // each place's position in this tree
        let mut here: Vec<Option<u32>> = Vec::with_capacity(b.places.len() + 64);
        let mut k = 0;
        let least = |all: u32| ((all as f64 * how.part as f64) as u32).max(how.least);
        let root = t.top();
        if b.places.is_empty() {
            let (_, _, l) = t.numbers(root);
            if l[0].is_empty() || l[1].is_empty() { return; }
            b.places.push(Place { up: None, codes: Default::default(), turns: Default::default(), all: (0, 0.0) });
        }
        let mut few = 0;
        while k < b.places.len() {
            if self.had.len() <= k { self.had.push(Had::default()); }
            let id = match b.places[k].up {
                None => Some(root),
                Some((of, pair)) => here[of].and_then(|node| {
                    let (_, _, l) = t.numbers(node);
                    let i = l[0].iter().position(|a| a.code == pair[0])?;
                    let j = l[1].iter().position(|a| a.code == pair[1])?;
                    t.next(node, i, j)
                }),
            };
            here.push(id);
            let Some(id) = id else { k += 1; continue };
            self.places += 1;
            let (p, had) = (&mut b.places[k], &mut self.had[k]);
            // (it went, for want of room, and came again. A few less are lines that were under way and found no room)
            if *t.numbers(id).0 < had.all.0 / 2 { *had = Had::default(); }
            for x in 0..2 {
                let (_, _, l) = t.numbers(id);
                let mut more = Vec::new();
                if k == 0 {
                    more.extend(p.codes[x].iter().filter(|c| !l[x].iter().any(|a| a.code == c.0)));
                }
                for a in l[x].iter().filter(|a| a.n > 0) {
                    if !p.codes[x].iter().any(|c| c.0 == a.code) {
                        p.codes[x].push((a.code, a.prior));
                        p.turns[x].push((0, 0.0));
                    }
                }
                if !more.is_empty() { t.add_turns(x, &more); }
                had.turns[x].resize(p.codes[x].len(), (0, 0.0));
                let l = t.numbers(id).2;
                for (c, (sum, had)) in p.codes[x].iter().zip(p.turns[x].iter_mut().zip(&mut had.turns[x])) {
                    if let Some(a) = l[x].iter_mut().find(|a| a.code == c.0) { add(sum, had, &mut a.n, &mut a.w); }
                }
            }
            let (n, w, _) = t.numbers(id);
            add(&mut p.all, &mut had.all, n, w);
            if k == 0 { few = least(*n); }
            t.changed(id);
            // what comes after it goes on the board too where enough lines do
            if b.places.len() < how.most {
                let (_, _, l) = t.numbers(id);
                let tried = l.map(|l| l.iter().enumerate().filter(|a| a.1.n >= few).map(|(i, a)| (i, a.code)).collect::<Vec<_>>());
                for &(i, c) in &tried[0] {
                    for &(j, d) in &tried[1] {
                        if b.known.contains_key(&(k, [c, d])) || b.places.len() >= how.most { continue; }
                        let Some(to) = t.next(id, i, j) else { continue };
                        if *t.numbers(to).0 < few { continue; }
                        b.known.insert((k, [c, d]), b.places.len());
                        b.places.push(Place { up: Some((k, [c, d])), codes: Default::default(), turns: Default::default(), all: (0, 0.0) });
                    }
                }
            }
            k += 1;
        }
    }
}

/// The turns that led from `old` to `now`: of the pairs that do, the one that most lines of a tree went through.
pub(crate) fn way(t: &mut impl Tree, e: &Engine, old: &State, now: &State) -> Option<[RawTurn; 2]> {
    let root = t.top();
    let tried = t.numbers(root).2.map(|l| l.iter().enumerate().filter(|a| a.1.n > 0).filter_map(|(i, a)| Some((i, RawTurn::unpack(a.code)))).collect::<Vec<_>>());
    let mut pairs = Vec::new();
    for &(i, a) in &tried[0] {
        for &(j, b) in &tried[1] {
            if let Some(id) = t.next(root, i, j) { pairs.push((*t.numbers(id).0, [a, b])); }
        }
    }
    pairs.sort_by_key(|p| std::cmp::Reverse(p.0));
    pairs.into_iter().map(|p| p.1).find(|turns| {
        let mut s = *old;
        e.step(&mut s, turns);
        s == *now
    })
}
/// What a tree has more than when it last came by goes to the sum, and it has the sum then.
fn add(sum: &mut Sum, had: &mut (u32, f32), n: &mut u32, w: &mut f32) {
    *sum = (sum.0 + *n as i64 - had.0 as i64, sum.1 + *w as f64 - had.1 as f64);
    (*n, *w) = (sum.0 as u32, sum.1 as f32);
    *had = (*n, *w);
}
/// Two lists of the same store.
pub(crate) fn two(acts: &mut [GAct], at: [usize; 2], len: u32) -> [&mut [GAct]; 2] {
    let n = [(len & 0xffff) as usize, (len >> 16) as usize];
    let first = (at[1] < at[0]) as usize;
    let (a, b) = acts.split_at_mut(at[1 - first]);
    let (a, b) = (&mut a[at[first]..][..n[first]], &mut b[..n[1 - first]]);
    if first == 0 { [a, b] } else { [b, a] }
}
