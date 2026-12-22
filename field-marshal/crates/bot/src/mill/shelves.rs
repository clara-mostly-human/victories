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
        Shelves { all: Vec::new(), now: [None; 2], line: VecDeque::new(), held: Vec::new(), free: Vec::new(), most: (bytes / 4 / SHELF).max(8), full: false }
    }
    fn out(&self) -> usize {
        self.all.len() - self.free.len()
    }
}

impl Mill<'_> {
    /// Where a list of so many codes at the most goes.
    pub(super) fn shelf(&mut self, short: bool, codes: usize) -> usize {
        assert!(codes <= SHELF, "a list of {codes} codes");
        let q = &mut self.shelves;
        let now = q.now[short as usize].filter(|i| q.all[*i].used + codes <= SHELF);
        let i = now.unwrap_or_else(|| {
            q.line.extend(q.now[short as usize]);
            let i = q.free.pop().unwrap_or_else(|| {
                q.all.push(Shelf::default());
                q.all.len() - 1
            });
            q.all[i].short = short;
            q.now[short as usize] = Some(i);
            q.full = q.out() > q.most;
            i
        });
        i * SHELF + q.all[i].used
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
        for n in &self.free {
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
        self.came = [true; 2];
        self.n.cleared += 1;
    }
}
