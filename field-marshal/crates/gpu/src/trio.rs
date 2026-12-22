//! Whole games of three ticks on the GPU (`trio.metal`): the CPU puts a position here once and
//! hears of it when it is done, some trips later. The games of two ticks under it are begun by
//! the GPU itself, in numbers for positions that are set aside for that; the lists of turns they
//! need and the GPU does not have are asked for.

use crate::duo::{asked, two, Done, GDuo, D_DUOS, D_HEAD, D_WHYS};
use crate::last::{as_told, at_place, kernel, LastGpu};
use crate::lines::*;
use crate::twos::{Made, T_WANT};

/// kept by the GPU from trip to trip
const T_TRIOS: i32 = 64;
const T_KIDS: i32 = 65;
const T_CELLS: i32 = 66;
const T_POOL: i32 = 67;
const T_SPARE: i32 = 68;
const T_HEAD: i32 = 69;
const T_NOW: i32 = 70;
const T_NEXT: i32 = 71;
const T_ASKS: i32 = 72;
const T_FLIGHT: i32 = 73;
const T_BOUNDS: i32 = 74;
const T_LISTS: i32 = 75;
const T_SLOTS: i32 = 76;
/// of a trip
const T_IN: i32 = 77;
pub(crate) const T_OUT: i32 = 78;
const T_DONE: i32 = 79;
const T_NEEDS: i32 = 80;
const T_OF: i32 = 81;
const T_WHYS: i32 = 91;
/// the tiles shots cross in three ticks, by where they are fired from and at (`misses3`)
const T_PATHS: i32 = 92;
const PATH_BITS: usize = 19;
/// what is known of one game of two ticks, used in others (`holds.metal`), then a `GStand` for each such game
pub(crate) const T_HOLDS: i32 = 95;
const HOLD_BITS: usize = 19;
const HOLD_WORDS: usize = 24;
const STAND_WORDS: usize = 19;

const TURNS: usize = 32;
const PAGES: usize = 12;
const PAGE: usize = 512;
/// kids for each game, pages for each
const KIDS: usize = 512;
const PAGES_EACH: usize = 24;
/// questions in a round, and parts of lines: as many again may come on top
const CAP_ASK: usize = 1 << 16;
const CAP_PART: usize = 1 << 16;
const MORE: usize = 1 << 16;
const FLIGHT_BITS: u32 = 17;
const BOUND_BITS: u32 = 21;
const LIST_BITS: u32 = 18;
const FAR: f64 = 1e6;
/// words of a `GTHead` before its lists
const HEAD: usize = 33;
/// the most bodies on a list, and groups of shots, of a game that can come here
pub const MOST_BODIES: u32 = 64;
pub const MOST_GROUPS: usize = 1024;

#[repr(C)]
struct GTrio {
    key: [u64; 2],
    other: [u64; 2],
    n_on: [u32; 2],
    wait: u32,
    hard: u32,
    on: [[u32; TURNS]; 2],
    page: [[[u32; PAGES]; TURNS]; 2],
    node: u32,
    ask: u32,
    goal: u32,
    tries: u32,
    cap: [f32; 2],
    lo: [f32; 2],
    hi: [f32; 2],
    near: [f32; 2],
    worth: [[f32; 2]; 2],
    under: [u32; 2],
    kids: u32,
    pad: u32,
}
const _: () = assert!(std::mem::size_of::<GTrio>() == 3456);

/// A new game of three ticks, or one of two whose lists are there now, for a trip to take.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct In3 {
    what: u32,
    codes: [u32; 2],
    n: [u32; 2],
    nb: [u32; 2],
    pad: u32,
}
impl In3 {
    pub fn new(id: u32) -> In3 {
        In3 { what: id | 1 << 31, ..Default::default() }
    }
    /// The game of two ticks at position `n` has these lists; None: it is the CPU's.
    pub fn lists(n: u32, l: Option<[List; 2]>) -> In3 {
        let Some(l) = l else { return In3 { what: n | 1 << 30, ..Default::default() } };
        In3 { what: n, codes: l.map(|l| l.at), n: l.map(|l| l.n), nb: l.map(|l| l.bodies), pad: 0 }
    }
}

/// A game of two ticks that waits for lists of turns.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Need {
    pub node: u32,
    /// bit 0 ours, 1 theirs
    pub missing: u32,
    /// what they go by (`put_two`)
    pub key: [u64; 2],
}

/// What a trip did for them.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Out {
    n_done: u32,
    n_need: u32,
    pub parts: u32,
    pub passes: u32,
    pub asks: u32,
    /// questions answered from the tables, and those that joined a game on its way
    pub told: u32,
    pub joined: u32,
    pub births: u32,
    /// no number for a position, no pages: it waited
    pub no_slot: u32,
    pub no_page: u32,
    parked: u32,
    /// pairs that came to another position when they were played again
    pub odd: u32,
    pub cells: u32,
    pub played: u32,
    pub misses: u32,
    pub rounds: u32,
    /// games done by `Done::why` (0 and 4), or the CPU's: 1 one under it is, 2 a pair of turns
    /// is, 3 the small game or no room, 5 no pages or
    /// kids left (it can begin again), 6 too many looks
    pub why: [u32; 8],
    /// where the lists of turns made there went, up to where there was room; how many, and how
    /// many could not be made
    pub codes: u32,
    pub codes_end: u32,
    pub n_made: u32,
    pub no_list: u32,
    /// looks that ended for want of room: no pages, no parts, no questions, or there at the end
    pub later: [u32; 4],
    /// questions answered from what is known of another position, those looked up, and those where that was wrong
    /// (`LastGpu::holds` = 2)
    pub held: u32,
    pub sought: u32,
    pub wrong: u32,
    pad: u32,
}
const _: () = assert!(std::mem::size_of::<Out>() == 144);

pub struct TriosBack<'a> {
    pub out: Out,
    pub done: &'a [Done],
    pub needs: &'a [Need],
    pub made: &'a [Made],
    /// what the answers rest on, by the games' numbers (those that are done)
    pub whys: &'a [Why3],
}

/// What the answer of a game of three ticks rests on: it is worth no more than `hi` to us with any other
/// shot of ours in the air as long as that touches none of the tiles `on[0]` (where the other is, in each of
/// the ticks: x and y by 8, a bit each), no less than `lo` with one of theirs and `on[1]`.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Why3 {
    pub on: [[u64; 3]; 2],
    pub lo: [f32; 2],
    pub hi: [f32; 2],
}

/// All that is asked of a game of three ticks, and what is known of it.
#[derive(Clone, Copy, Debug)]
pub struct Trio {
    pub node: u32,
    pub key: u128,
    pub other: u128,
    /// the turns to start with, as codes
    pub start: [u32; 2],
    /// its worth, or whether it is more than so much to a side
    pub cap: Option<(u8, f64)>,
    pub lo: f64,
    pub hi: f64,
    pub near: f64,
    /// the most a shot of a side adds to its move, where that is sure, and the most a hit more does
    pub worth: [Option<f64>; 2],
    pub hit: [Option<f64>; 2],
    /// the turns to start the games under it with
    pub under: [u32; 2],
}

impl LastGpu {
    /// Room for so many games of three ticks at a time. `born`: numbers of positions the GPU can
    /// use for the games under them. `slack`, `trust`, `asks`: as in `marshal::mill::Plan`.
    pub fn trio_room(&mut self, trios: usize, born: &[u32], slack: f32, trust: f32, asks: u32, tiles: u32, holds: u32) {
        (self.n_trios, self.n_born) = (trios, born.len());
        let free = |g: &mut LastGpu, which: i32, n: usize| {
            let l = g.buf_of::<u32>(0, which, 16 + n);
            l[0] = n as u32;
            l[16..].iter_mut().zip(0..).for_each(|(p, k)| *p = k);
        };
        self.buf_of::<GTrio>(0, T_TRIOS, trios);
        self.buf_of::<[u32; 16]>(0, T_KIDS, KIDS * trios);
        self.buf_of::<[f32; 2]>(0, T_CELLS, PAGES_EACH * trios * PAGE);
        free(self, T_POOL, PAGES_EACH * trios);
        free(self, T_SPARE, KIDS * trios);
        free(self, T_SLOTS, born.len());
        self.buf_of::<u32>(0, T_SLOTS, 16 + born.len())[16..].copy_from_slice(born);
        let births = 2 * trios;
        let fin = births + CAP_ASK + MORE;
        let h = self.buf_of::<u32>(0, T_HEAD, HEAD + fin + trios);
        h[..HEAD].fill(0);
        h[27] = tiles;
        h[32] = holds;
        h[13..24].copy_from_slice(&[trios as u32, CAP_ASK as u32, CAP_PART as u32, asks, (1 << FLIGHT_BITS) - 1, (1 << BOUND_BITS) - 1, (1 << LIST_BITS) - 1, slack.to_bits(), trust.to_bits(), births as u32, fin as u32]);
        self.buf_of::<u32>(0, T_NOW, 16 + 4 * (CAP_PART + MORE))[0] = 0;
        self.buf_of::<u32>(0, T_NEXT, 16 + 4 * (CAP_PART + MORE))[0] = 0;
        self.buf_of::<[u32; 8]>(0, T_ASKS, 2 * (CAP_ASK + MORE));
        self.buf_of::<u32>(0, T_FLIGHT, 1 << FLIGHT_BITS).fill(0);
        self.buf_of::<[u64; 4]>(0, T_BOUNDS, 1 << BOUND_BITS).fill([1; 4]);
        self.buf_of::<[u64; 4]>(0, T_LISTS, 1 << LIST_BITS).fill([0; 4]);
        self.buf_of::<[u64; 4]>(0, T_PATHS, 1 << PATH_BITS).fill([0; 4]);
        self.buf_of::<u64>(0, T_HOLDS, (HOLD_WORDS << HOLD_BITS) + STAND_WORDS * born.len()).fill(0);
        self.twos_room();
    }

    /// Writes a game down as number `id`: its position is at `t.node`.
    pub fn put_trio(&mut self, id: u32, t: &Trio) {
        let words = |k: u128| [(k >> 64) as u64, k as u64];
        let d = &mut self.buf_of::<GTrio>(0, T_TRIOS, id as usize + 1)[id as usize];
        (d.key, d.other) = (words(t.key), words(t.other));
        (d.on[0][0], d.on[1][0]) = (t.start[0], t.start[1]);
        d.node = t.node;
        (d.goal, d.cap) = asked(t.cap);
        (d.lo, d.hi, d.near) = (two(t.lo), two(t.hi), two(t.near));
        d.worth = [0, 1].map(|z| [t.worth[z].unwrap_or(FAR) as f32, t.hit[z].unwrap_or(FAR) as f32]);
        d.under = t.under;
    }

    /// A list for games of two ticks, by `key`, for the GPU to find by itself. False: there is
    /// no room for more.
    pub fn put_two(&mut self, key: u64, l: List) -> bool {
        let all = self.buf_of::<[u64; 4]>(0, T_LISTS, 1 << LIST_BITS);
        let at = (key.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 40) as usize;
        let (a, b) = (l.at as u64 | (l.n as u64) << 32, l.bodies as u64);
        for k in 0..32 {
            let s = &mut all[(at + k) & ((1 << LIST_BITS) - 1)];
            if *s == [0; 4] {
                *s = [key ^ a ^ b.rotate_left(29), a, b, 0];
                return true;
            }
        }
        false
    }

    /// None of them is there any more. (No trip is away.)
    pub fn no_twos(&mut self) {
        self.buf_of::<[u64; 4]>(0, T_LISTS, 1 << LIST_BITS).fill([0; 4]);
    }
    /// Which of the first numbers, those for the games begun there, are such a game that is not
    /// done.
    pub fn born_there(&self) -> Vec<bool> {
        if self.n_trios == 0 {
            return Vec::new();
        }
        let n = self.n_born;
        self.buf_of::<GDuo>(0, D_DUOS, n).iter().map(|d| d.live != 0).collect()
    }

    /// Makes a trip ready for them, and has what is in `l` taken in. `codes`: where the lists of
    /// turns it makes can go.
    pub(crate) fn trios_go(&mut self, slot: usize, l: &[In3], codes: [u32; 2]) -> Vec<u32> {
        self.buf_of::<In3>(slot, T_IN, l.len()).copy_from_slice(l);
        self.buf_of::<Out>(slot, T_OUT, 1)[0] = Out { codes: codes[0], codes_end: codes[1], ..Default::default() };
        self.twos_go(slot);
        self.buf_of::<Done>(slot, T_DONE, self.n_trios);
        self.buf_of::<Need>(slot, T_NEEDS, self.n_born);
        self.buf_of::<Why3>(slot, T_WHYS, self.n_trios);
        self.buf_of::<[u32; 4]>(slot, T_OF, CAP_PART + MORE);
        let mut runs = places(&[(8, T_IN), (12, T_SLOTS), (18, T_TRIOS), (19, T_KIDS), (20, T_HEAD)]);
        runs.extend([kernel("trio_in"), l.len() as u32]);
        runs
    }

    /// What `duo_go` needs to tell those that wait for a game.
    pub(crate) fn duo_goes(&self) -> Vec<u32> {
        places(&[(12, T_SLOTS), (18, T_TRIOS), (19, T_KIDS), (20, T_HEAD), (27, T_BOUNDS)])
    }

    /// Round `k`: `next` is where games of two ticks wait for the round after it, `plain` puts
    /// the buffers where the lines' programs look for them.
    pub(crate) fn trio_round(&self, k: usize, next: i32, plain: &[u32]) -> Vec<u32> {
        let (now, then) = if k % 2 == 0 { (T_NOW, T_NEXT) } else { (T_NEXT, T_NOW) };
        let told = |word: u32| as_told(4 * word);
        let mut runs = places(&[(9, T_OUT), (24, now), (25, then)]);
        runs.extend([kernel("trio_round"), 1]);
        runs.extend(places(&[(13, T_OF), (21, T_TRIOS), (23, T_POOL)]));
        runs.extend([kernel("trio_lay"), told(54), kernel("duo_laid"), 1]);
        runs.extend(plain);
        #[rustfmt::skip]
        runs.extend([
            at_place(8), B_WAYS as u32, kernel("line_bodies"), told(60), kernel("line_shots"), told(63), kernel("line_clear"), told(66),
            kernel("line_same"), told(63), kernel("line_groups"), 1, kernel("play_lines"), as_told(8), kernel("miss_groups"), 1,
        ]);
        runs.extend(places(&[(13, T_OF), (18, T_TRIOS), (22, T_KIDS), (23, T_SPARE), (24, T_BOUNDS), (25, T_HEAD)]));
        runs.extend([kernel("trio_misses"), as_told(36)]);
        runs.extend(places(&[(18, B_LINES), (21, T_TRIOS), (22, T_CELLS)]));
        runs.extend([kernel("trio_cells"), told(63)]);
        runs.extend(places(&[(20, T_HEAD), (25, then)]));
        runs.extend([kernel("trio_count"), told(57)]);
        runs.extend(places(&[(9, T_OUT)]));
        runs.extend([kernel("trio_ready"), 1]);
        runs.extend(places(&[(6, T_DONE), (10, T_ASKS), (12, T_PATHS), (13, D_WHYS), (14, T_WHYS), (18, T_TRIOS), (19, T_KIDS), (23, T_POOL), (24, B_LEGS)]));
        runs.extend([kernel("trio_pass"), told(77), kernel("trio_wanted"), 1]);
        runs.extend(places(&[(24, T_SPARE)]));
        runs.extend([kernel("trio_free"), told(69)]);
        runs.extend(places(&[(12, T_SLOTS), (14, T_FLIGHT), (21, D_DUOS), (27, T_BOUNDS)]));
        runs.extend([kernel("trio_asks"), told(54), kernel("trio_born"), 1]);
        #[rustfmt::skip]
        runs.extend(places(&[
            (4, D_DUOS), (6, T_TRIOS), (7, T_KIDS), (8, B_WAYS), (11, D_HEAD), (13, T_WANT), (15, T_LISTS), (18, D_WHYS), (19, T_HOLDS),
            (21, B_WINS), (22, B_AROUND), (23, B_REACH), (24, B_LEGS), (25, next),
        ]));
        runs.extend([kernel("trio_birth"), told(69)]);
        runs.extend(self.twos_round(T_NEEDS, T_LISTS));
        runs
    }

    /// Moves whose tiles are not known, by why (`GTHead`).
    pub fn why_not(&self) -> [u32; 4] {
        self.buf_of::<u32>(0, T_HEAD, HEAD)[28..32].try_into().unwrap()
    }
    pub fn trios_back(&self, slot: usize) -> TriosBack<'_> {
        let out = self.buf_of::<Out>(slot, T_OUT, 1)[0];
        TriosBack { out, done: self.buf_of(slot, T_DONE, out.n_done as usize), needs: self.buf_of(slot, T_NEEDS, out.n_need as usize), made: self.twos_made(slot, out.n_made as usize), whys: self.buf_of(slot, T_WHYS, self.n_trios) }
    }

    /// What nobody has, while nothing is on its way: pages, kids, numbers for positions. (All of
    /// them when no game is here.)
    pub fn trio_free(&self) -> [usize; 3] {
        [T_POOL, T_SPARE, T_SLOTS].map(|b| self.buf_of::<u32>(0, b, 16)[0] as usize)
    }
    pub fn trio_all(&self) -> [usize; 3] {
        [PAGES_EACH * self.n_trios, KIDS * self.n_trios, self.n_born]
    }
}

pub(crate) fn places(l: &[(i32, i32)]) -> Vec<u32> {
    l.iter().flat_map(|(p, b)| [at_place(*p), *b as u32]).collect()
}
