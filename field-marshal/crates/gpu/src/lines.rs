//! Whole lines of positions' tables on the GPU: one turn of one side against every turn of the
//! other, each pair played for a tick and what is left after it looked up in the CPU's own
//! tables (`cells.metal`). The positions and their lists of turns stay with the GPU for as long
//! as the caller works on them.

use crate::last::LastGpu;
use crate::*;

const B_MISS_STATES: i32 = 4;
const B_MISS_FLIGHTS: i32 = 6;
const B_LIM: i32 = 15;
const B_NODES: i32 = 16;
const B_CODES: i32 = 17;
const B_LINES: i32 = 18;
const B_CELL_LINE: i32 = 19;
const B_CELLS: i32 = 20;
const B_WINS: i32 = 21;
const B_AROUND: i32 = 22;
const B_REACH: i32 = 23;
const B_LEGS: i32 = 24;
const B_LAST: i32 = 25;
const B_N_MISS: i32 = 26;
const B_MISSES: i32 = 27;
const B_STATES: i32 = 28;
const B_FLIGHTS: i32 = 29;
const B_NEAR: i32 = 30;
const K_LINES: u32 = 3;

/// `marshal::window::Window` for the GPU.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct GWin {
    pub seed: u64,
    /// gun, repulsor, frost: cooldown, damage, tiles
    pub arms: [[i32; 3]; 3],
    /// and their numbers in the rules (-1: none)
    pub at: [i32; 3],
    pub fuse: i32,
    pub late: i32,
    pub slam: i32,
    pub heal: i32,
    pub lo: [i32; 2],
    pub hi: [i32; 2],
    pub walls: i32,
    pub around: i32,
    pub reach: i32,
    pub speed: i32,
}
const _: () = assert!(std::mem::size_of::<GWin>() == 104);

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GNode {
    world_x: u32,
    pad: u32,
    codes: [u32; 2],
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GLine {
    node: u32,
    first: u32,
    turn: u32,
    pad: u32,
}

/// What became of one pair of turns.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Cell {
    /// the worth of the ticks after it: an f64's bits (`HIT`) or a whole number (`EVEN`)
    pub v: u64,
    /// the tick's gain
    pub g: i16,
    pub floor: [i16; 2],
    pub what: u16,
}
pub const HIT: u16 = 0;
pub const EVEN: u16 = 1;
/// not in the table: it is among the misses
pub const MISS: u16 = 2;
/// the CPU must play it
pub const CPU: u16 = 3;
/// a miss there was no more room for: ask again
pub const FULL: u16 = 4;

impl Cell {
    /// The worth of the pair, if it was found.
    pub fn worth(&self) -> Option<f64> {
        match self.what {
            HIT => Some(self.g as f64 + f64::from_bits(self.v)),
            EVEN => Some((self.g as i64 + self.v as i64) as f64),
            _ => None,
        }
    }
}

/// Where a pair leads that is not in the tables.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Miss {
    /// its key seen from our seat, and from theirs
    pub k: [u64; 2],
    pub o: [u64; 2],
    /// `last::side_key` of our turns there, and theirs
    pub side: [u64; 2],
    pub cell: u32,
    /// our hp lead there
    pub here: i32,
}
impl Miss {
    pub fn key(&self) -> u128 {
        (self.k[0] as u128) << 64 | self.k[1] as u128
    }
    pub fn other(&self) -> u128 {
        (self.o[0] as u128) << 64 | self.o[1] as u128
    }
}

/// A line asked for: a node's turn `turn` against every turn of the other side's list, `cells`
/// of them.
#[derive(Clone, Copy, Debug)]
pub struct Line {
    pub node: u32,
    /// the turn is theirs, and the cells run over ours
    pub theirs: bool,
    pub turn: u32,
    pub cells: u32,
}

/// What the windows of the maps come to, side by side.
#[derive(Default)]
pub struct Windows {
    wins: Vec<GWin>,
    around: Vec<u64>,
    reach: Vec<u8>,
}

impl LastGpu {
    /// The tables to look worths up in: of last ticks, and of longer games (`Cache::memory`).
    pub fn look_in(&mut self, last: (*const u8, usize, u32), near: (*const u8, usize, u32)) -> [u32; 2] {
        self.wrap(B_LAST, last.0, last.1);
        self.wrap(B_NEAR, near.0, near.1);
        [last.2, near.2]
    }

    /// The window of world `w`: `win` with its tables (`around`: none if the map has no walls),
    /// and the lines of shots, the same for every world.
    pub fn put_window(&mut self, all: &mut Windows, w: u32, mut win: GWin, around: &[u64], reach: &[u8], legs: &[u8]) {
        win.around = all.around.len() as i32;
        win.reach = all.reach.len() as i32;
        all.around.extend(around);
        all.reach.extend(reach);
        all.wins.resize(all.wins.len().max(w as usize + 1), GWin::default());
        all.wins[w as usize] = win;
        self.send(B_WINS, &all.wins);
        self.send(B_AROUND, &all.around);
        self.send(B_REACH, &all.reach);
        self.send(B_LEGS, legs);
    }

    /// Puts a position at `n`, `d` ticks left after the pairs to be played, with its turns'
    /// codes at `codes`. False: it does not fit.
    pub fn put_node(&mut self, n: u32, e: &Engine, s: &State, w: u32, x: usize, d: u32, codes: [u32; 2]) -> bool {
        let n = n as usize;
        let st = &mut self.buf_of::<GState>(0, B_STATES, n + 1)[n];
        let fl = &mut self.buf_of::<GFlight>(0, B_FLIGHTS, (n + 1) * GP)[n * GP..];
        self.buf_of::<GNode>(0, B_NODES, n + 1)[n] = GNode { world_x: w | (x as u32) << 8 | d << 9, pad: 0, codes };
        pack(e, s, st, fl)
    }
    /// The position at `n`.
    pub fn node(&self, n: u32) -> State {
        from_g(&self.buf_of::<GState>(0, B_STATES, n as usize + 1)[n as usize])
    }
    /// Room for so many positions and codes, made before the work starts.
    pub fn make_room(&mut self, nodes: usize, codes: usize) {
        self.buf_of::<GState>(0, B_STATES, nodes);
        self.buf_of::<GFlight>(0, B_FLIGHTS, nodes * GP);
        self.buf_of::<GNode>(0, B_NODES, nodes);
        self.buf_of::<u32>(0, B_CODES, codes);
    }
    pub fn put_codes(&mut self, at: usize, codes: &[u32]) {
        self.buf_of::<u32>(0, B_CODES, at + codes.len())[at..].copy_from_slice(codes);
    }

    pub fn codes(&self, at: usize, n: usize) -> &[u32] {
        &self.buf_of::<u32>(0, B_CODES, at + n)[at..]
    }

    /// Plays the lines; `masks` are the tables' last slots, `most` the most misses to write
    /// down. `keys_only`: nothing is looked up, so every pair that does not end the game is a
    /// miss (a check).
    pub fn send_lines(&mut self, slot: usize, lines: &[Line], masks: [u32; 2], most: usize, keys_only: bool) -> Result<u32, String> {
        let out = self.buf_of::<GLine>(slot, B_LINES, lines.len());
        let mut n = 0;
        for (l, o) in lines.iter().zip(out) {
            *o = GLine { node: l.node, first: n, turn: l.turn | (l.theirs as u32) << 31, pad: 0 };
            n += l.cells;
        }
        let of = self.buf_of::<u32>(slot, B_CELL_LINE, n as usize);
        let mut at = 0;
        for (i, l) in lines.iter().enumerate() {
            of[at..at + l.cells as usize].fill(i as u32);
            at += l.cells as usize;
        }
        self.buf_of::<Cell>(slot, B_CELLS, n as usize);
        let most = most.min(n as usize);
        self.buf_of::<Miss>(slot, B_MISSES, most);
        self.buf_of::<GState>(slot, B_MISS_STATES, most);
        self.buf_of::<GFlight>(slot, B_MISS_FLIGHTS, most * GP);
        self.buf_of::<u32>(slot, B_N_MISS, 1)[0] = 0;
        self.buf_of::<u32>(slot, B_LIM, 4).copy_from_slice(&[masks[0], masks[1], most as u32, keys_only as u32]);
        self.commit(slot, &[K_LINES, n])?;
        Ok(n)
    }

    /// The cells and misses of a slot whose lines are done (`cells` as `send_lines` gave it), and
    /// the line of each cell.
    pub fn lines_back(&self, slot: usize, cells: u32, most: usize) -> (&[Cell], &[Miss], &[u32]) {
        let n = (self.buf_of::<u32>(slot, B_N_MISS, 1)[0] as usize).min(most.min(cells as usize));
        (self.buf_of::<Cell>(slot, B_CELLS, cells as usize), self.buf_of::<Miss>(slot, B_MISSES, n), self.buf_of::<u32>(slot, B_CELL_LINE, cells as usize))
    }
    /// The position of a miss.
    pub fn miss_state(&self, slot: usize, m: usize) -> State {
        from_g(&self.buf_of::<GState>(slot, B_MISS_STATES, m + 1)[m])
    }
}
