//! Whole games of two ticks on the GPU (`duo.metal`): a position is put here once, and its worth
//! comes back when it is done, some trips later.

use crate::last::{as_told, at_place, kernel, LastGpu};
use crate::lines::*;
use crate::trio::{places, In3, T_HOLDS, T_OUT};
use crate::{flown_on, GState, GWay, GP};
use victris_engine::{Engine, State};

/// `GDuo` for each node, the cells of their lines, the pages of those that are free, and the
/// lines waiting (the rounds take turns with two of them)
pub(crate) const D_DUOS: i32 = 51;
pub(crate) const D_CELLS: i32 = 52;
pub(crate) const D_POOL: i32 = 53;
pub(crate) const D_NOW: i32 = 54;
pub(crate) const D_NEXT: i32 = 55;
const D_IN: i32 = 56;
pub(crate) const D_HEAD: i32 = 57;
const D_DONE: i32 = 58;
const D_HELP: i32 = 59;
const D_READY: i32 = 60;
const D_AGAIN: i32 = 61;
const D_PARTS: i32 = 62;
/// next to the cells: on which tiles the one whose line it is stands; and what answers rest on (`duo_why`)
const D_RESTS: i32 = 88;
pub(crate) const D_WHYS: i32 = 90;
const WHY_BITS: u32 = 21;
/// parts of lists gone over in a round
const CAP_PARTS: usize = 1 << 18;
const TURNS: usize = 32;
const PAGES: usize = 12;
const PAGE: usize = 512;
/// the most turns a side can have
pub const MOST_TURNS: u32 = (PAGES * PAGE) as u32;
const CAP_HELP: usize = 1024;
/// a new game, among what a trip takes with it
pub const NEW: u32 = 1 << 31;

#[repr(C)]
pub(crate) struct GDuo {
    key: [u64; 2],
    other: [u64; 2],
    n_on: [u32; 2],
    wait: u32,
    hard: u32,
    on: [[u32; TURNS]; 2],
    page: [[[u32; PAGES]; TURNS]; 2],
    // (the GPU's own)
    v: [f32; 2],
    n_mix: [u32; 2],
    mix: [[u32; TURNS]; 2],
    odds: [[[f32; 2]; TURNS]; 2],
    chunk: [u32; 2],
    goal: u32,
    /// (of one the GPU began for a game of three ticks: `trio`)
    chain: u32,
    cap: [f32; 2],
    pub(crate) live: u32,
    pic: u32,
}
const _: () = assert!(std::mem::size_of::<GDuo>() == 4192);

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Done {
    pub(crate) node: u32,
    /// the turns played most, ours and theirs, as codes
    pub top: [u32; 2],
    /// why there is no worth: 1 a pair of turns was the CPU's, 2 no answer to a small game, 3
    /// more turns in play than there is room for; 4: it is between `lo` and `hi`
    pub why: u32,
    v: u64,
    lo: u64,
    hi: u64,
}
impl Done {
    pub fn node(&self) -> u32 {
        self.node & !(1 << 31)
    }
    /// its worth; None: the caller has to work it out
    pub fn worth(&self) -> Option<f64> {
        (self.node >> 31 == 0).then(|| f64::from_bits(self.v))
    }
    /// what was asked is settled, its worth is not: at least, at most
    pub fn bound(&self) -> Option<(f64, f64)> {
        (self.why == 4).then(|| (f64::from_bits(self.lo), f64::from_bits(self.hi)))
    }
}

/// A last tick the caller has to work out.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Help {
    k: [u64; 2],
    o: [u64; 2],
    world_x: u32,
    pad: u32,
    s: GState,
}
impl Help {
    pub fn key(&self) -> u128 {
        (self.k[0] as u128) << 64 | self.k[1] as u128
    }
    pub fn other(&self) -> u128 {
        (self.o[0] as u128) << 64 | self.o[1] as u128
    }
    /// which world, and our seat
    pub fn world_x(&self) -> (u32, usize) {
        (self.world_x & 127, (self.world_x >> 8 & 1) as usize)
    }
    pub fn state(&self, e: &Engine) -> State {
        flown_on(e, &self.s)
    }
}

/// What a trip did.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Head {
    n_done: u32,
    n_help: u32,
    n_again: u32,
    /// lines left for the next trip
    pub waiting: u32,
    cap_help: u32,
    n_in: u32,
    best: [u32; 2],
    pub cells: u32,
    pub lines: u32,
    pub played: u32,
    pub misses: u32,
    pub ones: u32,
    back: [u32; 2],
    pub mixed: u32,
    pub games: u32,
    pub rounds: u32,
    /// some lines had to wait for pages
    pub no_page: u32,
    slack: f32,
    /// games that were begun here for longer ones and are done, and those of them that are the CPU's
    pub born_done: u32,
    pub born_hard: u32,
    pad: [u32; 10],
}
const _: () = assert!(std::mem::size_of::<Head>() == 128);

/// A number as the GPU has them: two floats.
pub(crate) fn two(v: f64) -> [f32; 2] {
    let v = v.clamp(-1e6, 1e6);
    [v as f32, (v - v as f32 as f64) as f32]
}
/// What is asked of a game: its worth, or whether it is more than so much to a side.
pub(crate) fn asked(cap: Option<(u8, f64)>) -> (u32, [f32; 2]) {
    (cap.map_or(0, |c| 1 + c.0 as u32), cap.map_or([0.0; 2], |c| two(c.1)))
}

pub struct DuosBack<'a> {
    pub head: Head,
    pub done: &'a [Done],
    /// last ticks to put in the table, and the lines that wait for them: to go with a later trip
    pub help: &'a [Help],
    pub again: &'a [u32],
}

/// What the answer of a game of two ticks rests on (`GWhy` in duo.metal): as `trio::Why3`, but seen from where
/// the fighter stands, in the picture of the key.
#[derive(Clone, Copy, Debug)]
pub struct Why2 {
    pub lo: f64,
    pub hi: f64,
    pub on: [[u64; 2]; 2],
}
fn why_mix(q: &[u64; 8]) -> [u64; 2] {
    let (l, h, o) = (q[2], q[3], &q[4..]);
    let m = |v: u64, k: u64| v.wrapping_mul(k);
    let mut a = m(l, 0x9E3779B97F4A7C15).wrapping_add(m(h.rotate_left(21), 0xD6E8FEB86659FD93)).wrapping_add(m(o[0], 0xE7037ED1A0B428DB).rotate_left(7)).wrapping_add(m(o[1], 0x8EBC6AF09C88C6E3).rotate_left(31)).wrapping_add(m(o[2], 0x589965CC75374CC3).rotate_left(45)).wrapping_add(m(o[3], 0x1D8E4E27C47D124F));
    let mut b = m(h, 0xE7037ED1A0B428DB).wrapping_add(m(l.rotate_left(37), 0x8EBC6AF09C88C6E3)).wrapping_add(m(o[3], 0x9E3779B97F4A7C15).rotate_left(11)).wrapping_add(m(o[2], 0xD6E8FEB86659FD93).rotate_left(27)).wrapping_add(m(o[1], 0x1D8E4E27C47D124F).rotate_left(51)).wrapping_add(m(o[0], 0x589965CC75374CC3));
    a ^= a >> 29;
    b ^= b >> 31;
    [a, b]
}

impl LastGpu {
    /// What the answer of the game of two ticks with this key rests on. (It may be written at this moment: one
    /// half written is none.)
    pub fn why_two(&self, key: u128) -> Option<Why2> {
        let at = (key >> 64) as usize & ((1 << WHY_BITS) - 1);
        let q = &self.buf_of::<[u64; 8]>(0, D_WHYS, 1 << WHY_BITS)[at];
        // SAFETY: eight words of the table
        let q: [u64; 8] = std::array::from_fn(|i| unsafe { std::ptr::read_volatile(&q[i]) });
        let m = why_mix(&q);
        let num = |w: u64| f32::from_bits(w as u32) as f64 + f32::from_bits((w >> 32) as u32) as f64;
        (q[0] ^ m[0] == (key >> 64) as u64 && q[1] ^ m[1] == key as u64).then(|| Why2 { lo: num(q[2]), hi: num(q[3]), on: [[q[4], q[5]], [q[6], q[7]]] })
    }

    /// Of the games there: how many have such answers, by side and which of their two ticks are not known.
    pub fn whys_two(&self) -> [[u64; 4]; 2] {
        let mut n = [[0; 4]; 2];
        let mut h = [[0u32; 65]; 4];
        for q in self.buf_of::<[u64; 8]>(0, D_WHYS, 1 << WHY_BITS).iter().filter(|q| **q != [0; 8]) {
            let num = |w: u64| f32::from_bits(w as u32) as f64;
            for z in 0..2 {
                if [num(q[3]), -num(q[2])][z] < 500.0 {
                    h[2 * z][q[4 + 2 * z].count_ones() as usize] += 1;
                    h[2 * z + 1][q[5 + 2 * z].count_ones() as usize] += 1;
                    n[z][(q[4 + 2 * z] == !0) as usize + 2 * (q[5 + 2 * z] == !0) as usize] += 1;
                }
            }
        }
        eprintln!("tiles by number {h:?}");
        n
    }

    /// Room for so many games at a time (nodes under `nodes`), with `pages` pages of cells.
    pub fn duo_room(&mut self, nodes: usize, pages: usize) {
        assert!(nodes <= 1 << 24);
        self.n_duos = nodes;
        self.buf_of::<GDuo>(0, D_DUOS, nodes);
        self.buf_of::<[f32; 2]>(0, D_CELLS, pages * PAGE);
        self.buf_of::<u32>(0, D_RESTS, pages * PAGE);
        self.buf_of::<[u64; 8]>(0, D_WHYS, 1 << WHY_BITS);
        let pool = self.buf_of::<u32>(0, D_POOL, 16 + pages);
        pool[0] = pages as u32;
        pool[16..].iter_mut().zip(0..).for_each(|(p, k)| *p = k);
        // (a game has a line of each side waiting at the most)
        self.buf_of::<u32>(0, D_NOW, 16 + 2 * nodes)[0] = 0;
        self.buf_of::<u32>(0, D_NEXT, 16 + 2 * nodes)[0] = 0;
    }

    /// The fingerprints the worth of node `n` is kept under, the turns to start with, as codes,
    /// and what is asked: its worth, or whether it is more than so much to a side. `pic`: which picture (`SYMS`)
    /// its key is of.
    pub fn put_duo(&mut self, n: u32, key: u128, other: u128, start: [u32; 2], cap: Option<(u8, f64)>, pic: Option<u32>) {
        let two = |k: u128| [(k >> 64) as u64, k as u64];
        let d = &mut self.buf_of::<GDuo>(0, D_DUOS, n as usize + 1)[n as usize];
        (d.key, d.other) = (two(key), two(other));
        (d.on[0][0], d.on[1][0]) = (start[0], start[1]);
        (d.goal, d.cap) = asked(cap);
        (d.chain, d.live, d.pic) = (0, 0, pic.map_or(0, |p| p + 1));
    }

    /// Plays `rounds` rounds of the games that are here, with those of `what` (nodes with `NEW`,
    /// and lines that came back in `again`). `best`: the turns to start with, as codes;
    /// `cells`: the most pairs in a round; `slack`: what a turn left out may be better by; the rest as in `send_lines`.
    /// `longer`: games of three ticks are here, and what goes to them (`trio`).
    pub fn send_duos(&mut self, slot: usize, what: &[u32], best: [u32; 2], masks: [u32; 2], cells: usize, most: usize, rounds: usize, slack: f32, longer: Option<(&[In3], [u32; 2])>) -> Result<(), String> {
        let nodes = self.n_duos;
        let head = &mut self.buf_of::<Head>(slot, D_HEAD, 1)[0];
        *head = Head { cap_help: CAP_HELP as u32, n_in: what.len() as u32, best, slack, ..Default::default() };
        self.buf_of::<u32>(slot, D_IN, what.len()).copy_from_slice(what);
        self.buf_of::<Done>(slot, D_DONE, nodes);
        self.buf_of::<Help>(slot, D_HELP, CAP_HELP);
        self.buf_of::<u32>(slot, D_READY, 2 * nodes);
        self.buf_of::<u32>(slot, D_AGAIN, 2 * nodes);
        self.buf_of::<GLine>(slot, B_LINES, cells);
        self.buf_of::<u32>(slot, B_CELL_LINE, cells + 32);
        self.buf_of::<u32>(slot, B_BASE_LINE, cells + 32);
        self.buf_of::<Cell>(slot, B_CELLS, cells);
        self.buf_of::<u32>(slot, B_STANDS, cells);
        self.buf_of::<u32>(slot, B_TO_PLAY, cells);
        self.buf_of::<u8>(slot, B_BASES, cells * BASE);
        self.buf_of::<u64>(slot, B_KINDS, cells);
        self.buf_of::<u32>(slot, B_SLOTS, 3 * cells + 64);
        self.buf_of::<Miss>(slot, B_MISSES, most);
        self.buf_of::<GState>(slot, B_MISS_STATES, most);
        self.buf_of::<GWay>(slot, B_MISS_FLIGHTS, most * GP);
        self.buf_of::<u32>(slot, B_LIM, 5).copy_from_slice(&[masks[0], masks[1], most as u32, 0, self.tiles as u32]);
        let count = self.buf_of::<u32>(slot, B_COUNT, 96);
        count.fill(0);
        count[53] = cells as u32;
        count[73] = CAP_PARTS as u32;
        count[84] = nodes as u32;
        self.buf_of::<[u32; 4]>(slot, D_PARTS, CAP_PARTS);
        let chain = self.chain(slot, most);
        let told = |word: u32| as_told(4 * word);
        let plain: Vec<u32> = [4, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 17, 18, 19, 20, 21, 22, 23, 24, 25, 27, 29, 30].into_iter().flat_map(|w| [at_place(w), w as u32]).collect();
        let ours = |now: i32, next: i32| {
            [(21, D_DUOS), (22, D_CELLS), (23, D_POOL), (24, now), (25, next), (6, D_DONE), (7, D_READY), (8, D_IN), (9, D_HELP), (11, D_HEAD), (13, D_AGAIN), (14, D_PARTS)].into_iter().flat_map(|(p, b)| [at_place(p), b as u32]).collect::<Vec<u32>>()
        };
        // (with VLAST_PROF: how long a play takes up to some points of it)
        static TRIES: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let tries = *TRIES.get_or_init(|| std::env::var("VLAST_TRY").is_ok());
        let mut runs = ours(D_NOW, D_NEXT);
        runs.extend([kernel("duo_in"), what.len() as u32]);
        if let Some((l, codes)) = longer {
            runs.extend(self.trios_go(slot, l, codes));
        }
        runs.extend([at_place(8), D_IN as u32, at_place(9), B_WAYS as u32, at_place(21), 21, at_place(24), 24, kernel("duo_ways"), what.len() as u32]);
        // (an even number of rounds, so that what waits is where the next trip looks for it)
        for k in 0..rounds.max(1).next_multiple_of(2) {
            let (now, next) = if k % 2 == 0 { (D_NOW, D_NEXT) } else { (D_NEXT, D_NOW) };
            runs.extend(&plain);
            runs.extend(ours(now, next));
            runs.extend([kernel("duo_round"), 1, kernel("duo_lay"), told(54), kernel("duo_laid"), 1]);
            runs.extend(&plain);
            #[rustfmt::skip]
            runs.extend([
                at_place(8), B_WAYS as u32, kernel("line_bodies@"), told(60), kernel("line_shots@"), told(63), kernel("line_clear"), told(66),
                kernel("line_same"), told(63), kernel("line_groups"), 1,
            ]);
            if tries {
                (kernel("play_lines#1")..=kernel("play_lines#6")).for_each(|k| runs.extend([k, as_told(8)]));
            }
            runs.extend([kernel("play_lines@"), as_told(8)]);
            runs.extend(&chain);
            runs.extend(&plain);
            runs.extend(ours(now, next));
            runs.extend(places(&[(29, D_RESTS)]));
            #[rustfmt::skip]
            runs.extend([
                kernel("duo_cells"), told(63), kernel("duo_help"), as_told(36), kernel("duo_count"), told(57),
                kernel("duo_ready"), 1, kernel("duo_solve"), told(77), kernel("big_groups"), 1, kernel("duo_solve_big"), told(81), kernel("part_groups"), 1,
                kernel("duo_best"), told(74),
            ]);
            runs.extend(self.duo_goes());
            runs.extend([kernel("duo_go"), told(69)]);
            runs.extend(places(&[(8, D_WHYS), (9, B_WAYS), (10, T_HOLDS), (12, T_OUT)]));
            runs.extend([kernel("duo_why"), told(77)]);
            if longer.is_some() {
                runs.extend(&plain);
                runs.extend(self.trio_round(k, next, &plain));
            }
        }
        runs.extend(ours(D_NOW, D_NEXT));
        runs.extend([kernel("duo_end"), 1]);
        self.commit(slot, &runs)
    }

    pub fn duos_back(&self, slot: usize) -> DuosBack<'_> {
        let head = self.buf_of::<Head>(slot, D_HEAD, 1)[0];
        DuosBack { head, done: self.buf_of(slot, D_DONE, head.n_done as usize), help: self.buf_of(slot, D_HELP, (head.n_help as usize).min(CAP_HELP)), again: self.buf_of(slot, D_AGAIN, head.n_again as usize) }
    }
    /// Takes games back that have not begun their next line, until so many pages are free: which
    /// they are. (While no trip of them is on its way.) When every line waits for a page, none is
    /// ever freed.
    pub fn take_back(&mut self, pages: usize) -> Vec<u32> {
        let now = self.buf_of::<u32>(0, D_NOW, 16 + 2 * self.n_duos);
        let pool = self.buf_of::<u32>(0, D_POOL, 16 + pages);
        let mut out: Vec<u32> = Vec::new();
        let n = now[0] as usize;
        for e in &now[16..16 + n] {
            if pool[0] as usize >= pages {
                break;
            }
            let node = e & 0xFF_FFFF;
            if out.contains(&node) {
                continue;
            }
            out.push(node);
            let l = self.node_of(node).2;
            let d = &mut self.buf_of::<GDuo>(0, D_DUOS, node as usize + 1)[node as usize];
            for z in 0..2 {
                let k = (l[1 - z].n as usize).div_ceil(PAGE);
                for p in d.page[z][..d.n_on[z] as usize].iter().filter(|p| p[0] != u32::MAX) {
                    let at = pool[0] as usize;
                    self.buf_of::<u32>(0, D_POOL, 16 + at + k)[16 + at..].copy_from_slice(&p[..k]);
                    pool[0] += k as u32;
                }
                // (as a code: one that the GPU began goes back as it is)
                let first = d.on[z][0] as usize;
                d.on[z][0] = self.codes(l[z].at as usize, l[z].n as usize)[first];
            }
        }
        let left: Vec<u32> = now[16..16 + n].iter().copied().filter(|e| !out.contains(&(e & 0xFF_FFFF))).collect();
        now[0] = left.len() as u32;
        now[16..16 + left.len()].copy_from_slice(&left);
        out
    }
    /// The pages a game with these lists is likely to need.
    pub fn duo_needs(l: &[List; 2]) -> usize {
        l.iter().map(|l| (l.n as usize).div_ceil(PAGE)).sum::<usize>() * 6
    }
    /// Pages nobody has (while nothing is on its way).
    pub fn duo_pages(&self) -> usize {
        self.buf_of::<u32>(0, D_POOL, 16)[0] as usize
    }
}
