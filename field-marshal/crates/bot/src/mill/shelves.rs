//! Where the lists of turns made here are kept with the GPU: on shelves, one after another. When
//! there are more than there is room for, the oldest are cleared, with no trip away: whoever wants
//! a list of theirs again has it made again.

use super::*;

/// The codes of a shelf.
const SHELF: usize = 1 << 21;

#[derive(Default)]
struct Shelf {
    used: usize,
    short: bool,
    lists: Vec<(desk::Key, List)>,
}
pub(super) struct Shelves {
    all: Vec<Shelf>,
    /// where short lists (for games of two ticks) and long ones go now
    now: [Option<usize>; 2],
    /// where the GPU puts those it makes, by trip
    there: [Option<usize>; 8],
    /// the full ones, the oldest first
    line: VecDeque<usize>,
    /// their lists are forgotten, but somebody still had one
    held: Vec<usize>,
    free: Vec<usize>,
    /// how many there should be
    most: usize,
    /// there are more: some have to be cleared
    pub full: bool,
}
impl Shelves {
    pub fn new(bytes: usize) -> Shelves {
        Shelves { all: Vec::new(), now: [None; 2], there: [None; 8], line: VecDeque::new(), held: Vec::new(), free: Vec::new(), most: (bytes / 4 / SHELF).max(8), full: false }
    }
    fn out(&self) -> usize {
        self.all.len() - self.free.len()
    }
    /// An empty one after `was`.
    fn next(&mut self, was: Option<usize>, short: bool) -> usize {
        self.line.extend(was);
        let i = self.free.pop().unwrap_or_else(|| {
            self.all.push(Shelf::default());
            self.all.len() - 1
        });
        self.all[i].short = short;
        self.full = self.out() > self.most;
        i
    }
}

impl Mill<'_> {
    /// Where a list of so many codes at the most goes.
    pub(super) fn shelf(&mut self, short: bool, codes: usize) -> usize {
        assert!(codes <= SHELF, "a list of {codes} codes");
        let q = &mut self.shelves;
        let now = q.now[short as usize].filter(|i| q.all[*i].used + codes <= SHELF);
        let i = now.unwrap_or_else(|| {
            let i = q.next(q.now[short as usize], short);
            q.now[short as usize] = Some(i);
            i
        });
        i * SHELF + q.all[i].used
    }
    /// Where the lists made in trip `s` go, up to where there is room.
    pub(super) fn shelf_there(&mut self, s: usize) -> [u32; 2] {
        let q = &mut self.shelves;
        let now = q.there[s].filter(|i| q.all[*i].used <= SHELF / 2);
        let i = now.unwrap_or_else(|| {
            let i = q.next(q.there[s], true);
            q.there[s] = Some(i);
            i
        });
        self.gpu.codes((i + 1) * SHELF, 0);
        [i * SHELF + q.all[i].used, (i + 1) * SHELF].map(|c| c as u32)
    }
    /// The lists trip `s` made; `to`: how far they go.
    pub(super) fn lists_there(&mut self, s: usize, made: &[Made], to: u32) {
        let i = self.shelves.there[s].expect("a shelf");
        self.shelves.all[i].used = (to as usize - i * SHELF).min(SHELF);
        for m in made {
            let k = trios::list_key(m.key);
            if self.h.check {
                self.check_made(k, m);
            }
            self.shelves.all[i].lists.push((k, m.list()));
            self.lists.entry(k).or_insert(m.list());
        }
        self.n.lists_there += made.len() as u64;
    }
    /// A list the GPU has made is the CPU's to the last code. (Its position may be another by now.)
    fn check_made(&mut self, k: desk::Key, m: &Made) {
        let e = self.worlds.iter().find(|q| q.w == Some(k.0)).unwrap().e;
        let (s, seat) = (self.gpu.node(m.node), m.seat as usize);
        if self.gpu.node_of(m.node).0 != k.0 || self.list_key(k.0, e, &s, seat, 2).0 != k {
            return;
        }
        let mut list = Vec::new();
        desk::make(self.h, e, &s, seat, 2, 0, &mut list);
        let codes: Vec<u32> = list.iter().map(|t| t.pack().unwrap()).collect();
        let l = m.list();
        let there = self.gpu.codes(l.at as usize, l.n as usize);
        if codes != there {
            let (a, b): (std::collections::HashSet<u32>, std::collections::HashSet<u32>) = (codes.iter().copied().collect(), there.iter().copied().collect());
            let only = |a: &std::collections::HashSet<u32>, b: &std::collections::HashSet<u32>| a.difference(b).take(6).map(|c| RawTurn::unpack(*c)).collect::<Vec<_>>();
            panic!("the GPU's list of {} turns is not the CPU's of {}: only there {:?}, only here {:?}, for fighter {seat} of {s:?}", l.n, codes.len(), only(&b, &a), only(&a, &b));
        }
        self.n.lists_checked += 1;
    }
    pub(super) fn on_shelf(&mut self, short: bool, k: desk::Key, l: List, codes: usize) {
        let q = &mut self.shelves;
        let i = q.now[short as usize].expect("a shelf");
        q.all[i].used += codes;
        q.all[i].lists.push((k, l));
    }

    /// Forgets the oldest lists. (No trip is away.)
    pub(super) fn clear_shelves(&mut self) {
        self.shelves.full = false;
        while self.shelves.out() - self.shelves.held.len() > self.shelves.most / 4 * 3 {
            let Some(i) = self.shelves.line.pop_front() else { break };
            for (k, l) in std::mem::take(&mut self.shelves.all[i].lists) {
                self.lists.remove(&k);
                self.infos.remove(&l.at);
                self.n.lists_gone += 1;
            }
            self.shelves.held.push(i);
        }
        // whoever is there still needs theirs
        let mut used = vec![false; self.shelves.all.len()];
        let mut there = vec![true; self.nodes.len()];
        for n in self.free.iter().chain(&self.longer) {
            there[*n as usize] = false;
        }
        let born = self.gpu.born_there();
        for n in there.iter().enumerate().filter(|(n, there)| **there && born.get(*n).is_none_or(|b| *b)).map(|(n, _)| n) {
            for l in self.gpu.node_of(n as u32).2 {
                if let Some(u) = used.get_mut(l.at as usize / SHELF) {
                    *u = true;
                }
            }
        }
        let q = &mut self.shelves;
        for i in std::mem::take(&mut q.held) {
            if used[i] {
                q.held.push(i);
            } else {
                q.all[i].used = 0;
                q.free.push(i);
            }
        }
        if !self.trios.is_empty() {
            self.gpu.no_twos();
            for (k, l) in self.shelves.all.iter().filter(|s| s.short).flat_map(|s| &s.lists) {
                self.gpu.put_two(trios::list_word(*k), *l);
            }
        }
        // (some of them may have been made for positions that are about to begin)
        self.came = [true; 3];
        self.n.cleared += 1;
        if std::env::var("MILL_LOG").is_ok() {
            eprintln!("trip {}: shelves cleared, {} of {} left, {} held", self.n.duo_trips, self.shelves.out(), self.shelves.all.len(), self.shelves.held.len());
        }
    }
}
