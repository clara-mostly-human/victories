//! Lists of turns two ticks from the end, made by the GPU (`twos.metal`) for the games that
//! `trio` begins there. The tables it needs for a map come from the CPU's own code.

use crate::last::{as_told, kernel, LastGpu};
use crate::lines::List;
use crate::trio::places;

/// kept by the GPU from trip to trip
const T_TWOS: i32 = 82;
const T_JOBS: i32 = 83;
const T_SHOTS: i32 = 84;
const T_ASKED: i32 = 85;
pub(crate) const T_WANT: i32 = 86;
/// of a trip
const T_MADE: i32 = 87;

/// a shot's way: the squares it crosses, how many tiles, and those
pub const WAY: usize = 16;
const JOBS: usize = 1024;
const BODIES: usize = 17;
const SHOTS: usize = 384;
/// lists a trip can make: `JOBS` in each of its rounds
const MADE: usize = 16 * JOBS;
/// ushorts for the numbers of all worlds, and of one
const HEADS: usize = 128 * HEAD;
const HEAD: usize = 128;

/// The tables of a map.
pub struct Twos {
    /// `of`: for every offset up to `wide` across and down its line, 65,535 for none
    pub wide: i32,
    pub of: Vec<u16>,
    /// the aims to look at, as offsets: for a move that ends on one tile, for any, and one it can
    /// be stopped on, by its direction: a dash, then a step
    pub lists: Vec<Vec<[i8; 2]>>,
    pub lines: usize,
    /// for every tile and line `WAY` numbers: which squares of 4 by 4 tiles a shot from there
    /// crosses in two ticks (four), how many tiles, and each as tick, row and column in 5 bits
    pub fans: Vec<u16>,
}

/// A list the GPU has made.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Made {
    /// what it goes by (`put_two`)
    pub key: u64,
    list: MadeList,
    /// the position it was made for, and the fighter
    pub node: u32,
    pub seat: u32,
    pad: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
struct MadeList {
    at: u32,
    n: u32,
    bodies: u32,
}
impl Made {
    pub fn list(&self) -> List {
        List { at: self.list.at, n: self.list.n, bodies: self.list.bodies }
    }
}
const _: () = assert!(std::mem::size_of::<Made>() == 32);

impl LastGpu {
    /// The tables of world `w`.
    pub fn put_twos(&mut self, w: u32, t: &Twos) {
        let mut at = self.twos.max(HEADS);
        // (a head is 64 words)
        let mut head = [0u32; HEAD / 2];
        let all = at + t.of.len() + t.lists.iter().map(|l| l.len()).sum::<usize>() + WAY + t.fans.len();
        let to = self.buf_of::<u16>(0, T_TWOS, all);
        let mut put = |l: &mut dyn Iterator<Item = u16>| {
            let from = at;
            for v in l {
                to[at] = v;
                at += 1;
            }
            from as u32
        };
        head[0] = t.wide as u32;
        head[1] = put(&mut t.of.iter().copied());
        head[2] = t.lines as u32;
        for (k, l) in t.lists.iter().enumerate() {
            head[4 + 2 * k] = put(&mut l.iter().map(|a| u16::from_le_bytes(a.map(|v| v as u8))));
            head[5 + 2 * k] = l.len() as u32;
        }
        // (each way is read in two pieces of 16 bytes)
        at = at.next_multiple_of(WAY);
        head[3] = at as u32;
        to[at..at + t.fans.len()].copy_from_slice(&t.fans);
        at += t.fans.len();
        self.twos = at;
        self.buf_of::<[u32; HEAD / 2]>(0, T_TWOS, 128)[w as usize] = head;
    }

    /// Room for what it works with.
    pub(crate) fn twos_room(&mut self) {
        self.buf_of::<u16>(0, T_TWOS, HEADS);
        self.buf_of::<[u64; 2]>(0, T_JOBS, JOBS);
        self.buf_of::<u32>(0, T_SHOTS, JOBS * BODIES * (1 + SHOTS));
        self.buf_of::<u32>(0, T_ASKED, 8192).fill(0);
        self.buf_of::<[u64; 3]>(0, T_WANT, self.n_born);
    }
    pub(crate) fn twos_go(&self, slot: usize) {
        self.buf_of::<Made>(slot, T_MADE, MADE);
    }
    /// After the games of a round were begun: those whose lists are missing get them. `needs`:
    /// what is left for the CPU; `next`, `lists`, `codes`: as in `trio_round`.
    pub(crate) fn twos_round(&self, needs: i32, lists: i32) -> Vec<u32> {
        let told = |word: u32| as_told(4 * word);
        let mut runs = places(&[(7, T_WANT), (8, T_TWOS), (12, T_JOBS), (14, T_ASKED)]);
        runs.extend([kernel("twos_want"), 1, kernel("twos_need"), told(69), kernel("twos_groups"), 1]);
        runs.extend(places(&[(13, T_SHOTS)]));
        runs.extend([kernel("twos_shots@"), told(35)]);
        runs.extend(places(&[(15, lists), (27, T_MADE)]));
        runs.extend([kernel("twos_put@"), told(32)]);
        runs.extend(places(&[(13, needs)]));
        runs.extend([kernel("twos_begin"), told(69)]);
        runs
    }
    pub(crate) fn twos_made(&self, slot: usize, n: usize) -> &[Made] {
        self.buf_of(slot, T_MADE, n)
    }
}
