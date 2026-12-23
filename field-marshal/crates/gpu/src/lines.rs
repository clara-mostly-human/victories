//! Whole lines of positions' tables on the GPU: one turn of one side against every turn of the
//! other, each pair played for a tick and what is left after it looked up in the CPU's own
//! tables (`cells.metal`). The positions and their lists of turns stay with the GPU for as long
//! as the caller works on them.

use crate::last::LastGpu;
use crate::*;

pub(crate) const B_MISS_STATES: i32 = 4;
pub(crate) const B_MISS_FLIGHTS: i32 = 6;
pub(crate) const B_LIM: i32 = 15;
pub(crate) const B_NODES: i32 = 16;
pub(crate) const B_CODES: i32 = 17;
pub(crate) const B_LINES: i32 = 18;
pub(crate) const B_CELL_LINE: i32 = 19;
pub(crate) const B_CELLS: i32 = 20;
pub(crate) const B_WINS: i32 = 21;
pub(crate) const B_AROUND: i32 = 22;
pub(crate) const B_REACH: i32 = 23;
pub(crate) const B_LEGS: i32 = 24;
pub(crate) const B_LAST: i32 = 25;
pub(crate) const B_COUNT: i32 = 26;
pub(crate) const B_MISSES: i32 = 27;
pub(crate) const B_STATES: i32 = 28;
pub(crate) const B_FLIGHTS: i32 = 29;
/// the nodes' shots in the air, as plays of the last two ticks need them
pub(crate) const B_WAYS: i32 = 63;
pub(crate) const B_NEAR: i32 = 30;
pub(crate) const B_BASES: i32 = 7;
pub(crate) const B_BASE_LINE: i32 = 10;
pub(crate) const B_KINDS: i32 = 11;
pub(crate) const B_STANDS: i32 = 12;
pub(crate) const B_SLOTS: i32 = 13;
pub(crate) const B_TO_PLAY: i32 = 14;
const K_LINES: u32 = 3;
const K_BODIES: u32 = 4;
const K_SHOTS: u32 = 5;
const K_CLEAR: u32 = 6;
const K_SAME: u32 = 7;
const K_GROUPS: u32 = 8;
/// bytes of a `GBase`
pub(crate) const BASE: usize = 30;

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
pub(crate) struct GNode {
    pub world_x: u32,
    pub pad: u32,
    pub codes: [u32; 2],
    pub n: [u32; 2],
    pub nb: [u32; 2],
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct GLine {
    node: u32,
    first: u32,
    turn: u32,
    base: u32,
    slots: u32,
    mask: u32,
    pad: [u32; 2],
}

/// A list of turns kept with the GPU: where, how many, and on how many bodies.
#[derive(Clone, Copy, Default, Debug)]
pub struct List {
    pub at: u32,
    pub n: u32,
    pub bodies: u32,
}

/// What became of one pair of turns.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Cell {
    /// the worth of the ticks after it: an f64's bits (`HIT`) or a whole number (`EVEN`); which
    /// of the misses it is (`MISS`)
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

impl List {
    /// the codes it takes
    pub fn room(&self) -> usize {
        (2 * self.n + self.bodies) as usize
    }
}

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
    /// `last::side_key` of our turns there, and theirs (of longer games: see `about`)
    pub side: [u64; 2],
    pub cell: u32,
    /// our hp lead there
    pub here: i32,
    /// the miss that stands for all like it, and what became of that one: `OPEN` and so on
    /// (`send_lines` with `chain`; the cells that wait for it name it)
    pub rep: u32,
    pub what: u16,
    pub val: i16,
}
/// a miss: not a last tick; worked out in the same trip; so, but for a game neither side has a
/// sure turn in; or it could not be, and is the CPU's
pub const OPEN: u16 = 0;
pub const SURE: u16 = 1;
pub const MIXED: u16 = 2;
pub const BACK: u16 = 3;
/// worked out all the same: its worth is an f64 (`side[0]`)
pub const DONE: u16 = 4;
impl Miss {
    pub fn key(&self) -> u128 {
        (self.k[0] as u128) << 64 | self.k[1] as u128
    }
    pub fn other(&self) -> u128 {
        (self.o[0] as u128) << 64 | self.o[1] as u128
    }
    /// What a position of two and more ticks is worth over its next tick, where that is known.
    pub fn about(&self) -> f64 {
        match self.side[1] {
            1 => self.side[0] as i64 as f64,
            2 => f64::from_bits(self.side[0]),
            _ => 0.0,
        }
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
    /// and the bodies they are on
    pub bodies: u32,
    /// the first turn of the list, and the first body, where the cells are a part of the line
    pub from: u32,
    pub from_body: u32,
}

/// What a trip brought.
pub struct Back<'a> {
    /// a cell is `cells[stands[i]]`: the pair played for all that come to the same
    cells: &'a [Cell],
    stands: &'a [u32],
    pub misses: &'a [Miss],
    /// pairs played
    pub played: u32,
}
impl Back<'_> {
    #[inline]
    pub fn cell(&self, i: usize) -> &Cell {
        &self.cells[self.stands[i] as usize]
    }
}

/// What the windows of the maps come to, side by side.
#[derive(Default)]
pub struct Windows {
    wins: Vec<GWin>,
    around: Vec<u64>,
    reach: Vec<u8>,
    /// worlds whose window is there
    there: Vec<bool>,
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
        all.there.resize(all.there.len().max(w as usize + 1), false);
        if std::mem::replace(&mut all.there[w as usize], true) {
            return;
        }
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

    /// Puts a position at `n`, `d` ticks left after the pairs to be played, with its turns in
    /// `l`. False: it does not fit.
    pub fn put_node(&mut self, n: u32, e: &Engine, s: &State, w: u32, x: usize, d: u32, l: [List; 2], fly: bool) -> bool {
        let n = n as usize;
        let st = &mut self.buf_of::<GState>(0, B_STATES, n + 1)[n];
        let fl = &mut self.buf_of::<GFlight>(0, B_FLIGHTS, (n + 1) * GP)[n * GP..];
        self.buf_of::<GNode>(0, B_NODES, n + 1)[n] = GNode { world_x: w | (x as u32) << 8 | d << 9, pad: 0, codes: l.map(|l| l.at), n: l.map(|l| l.n), nb: l.map(|l| l.bodies) };
        if fly {
            return pack(e, s, st, fl);
        }
        let Some(g) = to_g(s) else { return false };
        *st = g;
        true
    }
    /// The world, our seat and the lists of the position at `n`.
    pub fn node_of(&self, n: u32) -> (u32, usize, [List; 2]) {
        let q = &self.buf_of::<GNode>(0, B_NODES, n as usize + 1)[n as usize];
        (q.world_x & 127, (q.world_x >> 8 & 1) as usize, [0, 1].map(|z| List { at: q.codes[z], n: q.n[z], bodies: q.nb[z] }))
    }
    /// The position at `n`.
    pub fn node(&self, n: u32) -> State {
        from_g(&self.buf_of::<GState>(0, B_STATES, n as usize + 1)[n as usize])
    }
    /// Room for so many positions and codes, made before the work starts.
    pub fn make_room(&mut self, nodes: usize, codes: usize) {
        self.buf_of::<GState>(0, B_STATES, nodes);
        self.buf_of::<GFlight>(0, B_FLIGHTS, nodes * GP);
        self.buf_of::<GWay>(0, B_WAYS, nodes * GP);
        self.buf_of::<GNode>(0, B_NODES, nodes);
        self.buf_of::<u32>(0, B_CODES, codes);
    }
    /// Keeps a list of turns from `at` on; it takes `List::room` codes there. `groups`: turns that
    /// are several shots of a move at once (bit 31; `volley` in cells.metal), at its end. `more`:
    /// what `trio_pass` has to know of them, kept after the list.
    pub fn put_list(&mut self, e: &Engine, at: usize, turns: &[RawTurn], groups: &[u32], more: &[u32]) -> List {
        let mut bodies: Vec<u32> = Vec::with_capacity(64);
        let mut l: Vec<u32> = Vec::with_capacity(2 * turns.len() + 64);
        l.extend(turns.iter().map(|t| t.pack().expect("a turn with a code")));
        l.extend(groups);
        for (t, i) in turns.iter().zip(0..turns.len()) {
            let gun = matches!(t.attack, AttackIn::Named { attack, .. } if matches!(e.rules.attacks[attack as usize].kind, AttackKind::Projectile { .. }));
            let body = if gun { l[i] & 255 } else { l[i] };
            // (a move's shots come one after another)
            let b = bodies.iter().rposition(|b| *b == body).unwrap_or_else(|| {
                bodies.push(body);
                bodies.len() - 1
            });
            l.push(b as u32);
        }
        l.extend(groups.iter().map(|g| bodies.iter().position(|b| *b == g & 255).expect("a group's move") as u32));
        l.extend(&bodies);
        l.extend(more);
        self.buf_of::<u32>(0, B_CODES, at + l.len())[at..].copy_from_slice(&l);
        List { at: at as u32, n: (turns.len() + groups.len()) as u32, bodies: bodies.len() as u32 }
    }
    pub fn codes(&self, at: usize, n: usize) -> &[u32] {
        &self.buf_of::<u32>(0, B_CODES, at + n)[at..]
    }

    /// Plays the lines; `masks` are the tables' last slots, `most` the most misses to write
    /// down. `fold`: turns that come to the same are played once. `chain`: the last ticks that
    /// are not in the table are worked out as well. `keys_only`: nothing is looked
    /// up, so every pair that does not end the game is a miss (a check).
    pub fn send_lines(&mut self, slot: usize, lines: &[Line], masks: [u32; 2], most: usize, fold: bool, chain: bool, keys_only: bool) -> Result<u32, String> {
        let out = self.buf_of::<GLine>(slot, B_LINES, lines.len());
        let (mut n, mut nb, mut slots) = (0, 0, 0);
        for (l, o) in lines.iter().zip(out) {
            let room = (l.cells + l.cells / 2).next_power_of_two();
            *o = GLine { node: l.node, first: n, turn: l.turn | 1 << 30 | (l.theirs as u32) << 31, base: nb, slots, mask: room - 1, pad: [l.from, l.from_body] };
            n += l.cells;
            nb += l.bodies;
            slots += room;
        }
        let of = self.buf_of::<u32>(slot, B_CELL_LINE, n as usize);
        let of_base = self.buf_of::<u32>(slot, B_BASE_LINE, nb as usize);
        let (mut at, mut bt) = (0, 0);
        for (i, l) in lines.iter().enumerate() {
            of[at..at + l.cells as usize].fill(i as u32);
            of_base[bt..bt + l.bodies as usize].fill(i as u32);
            at += l.cells as usize;
            bt += l.bodies as usize;
        }
        self.buf_of::<Cell>(slot, B_CELLS, n as usize);
        let most = most.min(n as usize);
        self.buf_of::<Miss>(slot, B_MISSES, most);
        self.buf_of::<GState>(slot, B_MISS_STATES, most);
        self.buf_of::<GWay>(slot, B_MISS_FLIGHTS, most * GP);
        self.buf_of::<u32>(slot, B_LIM, 5).copy_from_slice(&[masks[0], masks[1], most as u32, keys_only as u32, self.tiles as u32]);
        let stands = self.buf_of::<u32>(slot, B_STANDS, n as usize);
        let to_play = self.buf_of::<u32>(slot, B_TO_PLAY, n as usize);
        let count = self.buf_of::<u32>(slot, B_COUNT, 96);
        count.fill(0);
        self.buf_of::<GWay>(0, B_WAYS, GP);
        let mut runs = vec![crate::last::at_place(8), B_WAYS as u32];
        if fold {
            self.buf_of::<u8>(slot, B_BASES, nb as usize * BASE);
            self.buf_of::<u64>(slot, B_KINDS, n as usize);
            self.buf_of::<u32>(slot, B_SLOTS, slots as usize);
            runs.extend([K_BODIES, nb, K_SHOTS, n, K_CLEAR, slots, K_SAME, n, K_GROUPS, 1, K_LINES, 0xFF << 24 | 8]);
        } else {
            for i in 0..n {
                (stands[i as usize], to_play[i as usize]) = (i, i);
            }
            count[1] = n;
            runs.extend([K_LINES, n]);
        }
        if chain {
            let more = self.chain(slot, most);
            runs.extend(more);
        }
        self.commit(slot, &runs)?;
        Ok(n)
    }

    /// What a slot whose lines are done brought (`cells` as `send_lines` gave it).
    pub fn lines_back(&self, slot: usize, cells: u32, most: usize) -> Back<'_> {
        let count = self.buf_of::<u32>(slot, B_COUNT, 5);
        let n = (count[0] as usize).min(most.min(cells as usize));
        Back { cells: self.buf_of(slot, B_CELLS, cells as usize), stands: self.buf_of(slot, B_STANDS, cells as usize), misses: self.buf_of(slot, B_MISSES, n), played: count[1] }
    }
    /// A miss of a slot whose lines are done.
    pub fn miss(&self, slot: usize, m: usize) -> Miss {
        self.buf_of::<Miss>(slot, B_MISSES, m + 1)[m]
    }
    /// The position of a miss.
    pub fn miss_state(&self, slot: usize, m: usize, e: &Engine) -> State {
        flown_on(e, &self.buf_of::<GState>(slot, B_MISS_STATES, m + 1)[m])
    }
}
