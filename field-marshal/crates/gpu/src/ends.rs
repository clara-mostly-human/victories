//! The last ticks of a wave (`wave.rs`) on the GPU: `ends.metal` hands them to `rows.metal` and takes what they are worth.
//! The ways to stand and the games that are known stay from one solve to the next.

use crate::last::*;

/// last ticks at a time
pub const ENDS: usize = 1 << 15;
/// ways to stand made in a round, at the most; lists of turns for them, bodies of a side
const STANDS: usize = 2048;
const BODS: usize = 34;
const KNOWN: usize = 1 << 21;
const WORDS: usize = 1 << 25;
const SLOTS: usize = 1 << 18;

/// The buffers by name, and bytes of each.
#[rustfmt::skip]
const BUFS: [(&str, i32, usize); 48] = [
    ("rules", 0, 0), ("walls", 1, 0), ("blocked", 2, 0), ("los", 3, 0), ("sweeps", 5, 0),
    ("bodies", 8, 20 << 21), ("turns", 9, 8 << 24), ("sides", 31, 32 * SLOTS), ("heads", 46, 32), ("aims", 47, 0), ("stands", 93, 32 * SLOTS), ("stand_ends", 94, 8 << 25),
    ("states", 128, 1472 * ENDS), ("ways", 129, 576 * ENDS), ("which", 130, 4 * ENDS), ("world_x", 131, 4 * ENDS), ("window", 132, 8 * ENDS), ("worth", 133, 8 * ENDS), ("whys", 134, 4 * ENDS),
    ("wave", ROWS, 256), ("trip", TRIP, 384), ("waits", 137, 16 * ENDS), ("want_tab", 138, 8 * ENDS), ("want", 139, 4 * ENDS), ("dressed", 140, 1472 * STANDS), ("nodes", 141, 32 * STANDS), ("lines", 142, 32 * STANDS),
    ("cell_line", 143, 4 * STANDS), ("game_miss", 144, 4 * STANDS), ("misses", 145, 64 * STANDS), ("needs", 146, 64 * STANDS), ("keys", 147, 8 * STANDS), ("made", 148, 32 * STANDS), ("need_of", 149, 8 * STANDS), ("asked", 150, 4 * ASKS),
    ("pairs", 151, 4 * (PAIRS + 32)), ("body_stand", 152, 4 * (ANY + 32)), ("alone", 153, 16 * ANY), ("hard", 154, 4 * PAIRS), ("fresh", 155, 156 * ENDS), ("open", 156, 156 * ENDS), ("wide", 157, 156 * ENDS),
    ("late", 158, 4 * ENDS), ("later", 159, 4 * ENDS), ("tiny", 160, 160 * ENDS), ("goes", 161, 4 * ENDS), ("again", AGAIN, 4 * ENDS), ("back", BACK, 8 * ENDS_CPU),
];
#[rustfmt::skip]
const MORE: [(&str, i32, usize); 8] = [
    ("plans", 162, 30 * KNOWN), ("rest", 163, 456 * ENDS), ("plain", 164, 4 * WORDS), ("plain_at", PLAIN_AT, 4 * SLOTS), ("plain_n", PLAIN_N, 8), ("known", GAMES, 16 * KNOWN),
    ("found", 168, 4 * 2 * STANDS * 17), ("shots", 169, 8 * 2 * STANDS * 17 * 64),
];
const ROWS: i32 = 135;
const TRIP: i32 = 136;
const PLAIN_AT: i32 = 165;
const PLAIN_N: i32 = 166;
const GAMES: i32 = 167;
const AGAIN: i32 = 170;
const BACK: i32 = 171;
/// (`ENDS_CPU` in ends.metal)
const ENDS_CPU: usize = 65536;
const ASKS: usize = (6 * STANDS).next_power_of_two();
const PAIRS: usize = STANDS * BODS * BODS;
const ANY: usize = STANDS * 2 * BODS;

/// The kernels in order, how many of each (a number; W+byte, T+byte: groups of 32, written there by one before) and what is where.
const RUNS: &str = "\
rows_begin@ 1 15=wave
line_clear W+104 13=want_tab
rows_want@ W+36 0=rules 4=states 7=which 8=world_x 11=stands 13=want_tab 15=wave 16=waits 18=plain_at 20=want
rows_round@ 1 15=wave 26=trip
line_clear W+104 13=asked
rows_dress@ T+48 4=states 8=world_x 15=wave 16=nodes 18=lines 19=cell_line 20=want 21=dressed 22=game_miss 26=trip 27=misses
ones_need T+48 0=rules 4=dressed 8=needs 9=keys 10=made 11=stands 12=need_of 13=asked 16=nodes 18=lines 19=cell_line 22=game_miss 23=sides 26=trip 27=misses
need_groups 1 26=trip
sides_bodies T+128 0=rules 1=walls 2=blocked 4=dressed 7=needs 8=bodies 16=nodes 18=lines 19=cell_line 22=game_miss 24=heads 26=trip 27=misses
stands_make T+372 10=made 11=need_of 12=needs 14=pairs 15=asked 16=nodes 17=body_stand 18=lines 19=cell_line 22=game_miss 23=sides 24=heads 26=trip 27=misses
ends_groups 1 14=pairs 17=body_stand 26=trip
stand_alone T+164 0=rules 1=walls 2=blocked 4=dressed 8=bodies 10=made 13=alone 16=nodes 17=body_stand 18=lines 19=cell_line 22=game_miss 27=misses
stand_pairs T+60 10=made 11=stand_ends 13=alone 14=pairs 15=hard 26=trip
hard_groups 1 26=trip
stand_bodies T+176 0=rules 1=walls 2=blocked 4=dressed 8=bodies 10=made 11=stand_ends 14=pairs 15=hard 16=nodes 18=lines 19=cell_line 22=game_miss 26=trip 27=misses
sides_shots T+140 0=rules 1=walls 2=blocked 4=dressed 5=sweeps 8=bodies 10=made 11=stand_ends 12=needs 13=found 15=shots 16=nodes 17=aims 18=lines 19=cell_line 22=game_miss 26=trip 27=misses
sides_put T+128 8=bodies 9=turns 10=made 12=needs 13=found 15=shots 16=nodes 18=lines 19=cell_line 22=game_miss 23=sides 24=heads 26=trip 27=misses
stands_put T+372 10=made 11=stands 16=nodes 17=keys 18=lines 19=cell_line 22=game_miss 23=sides 24=heads 26=trip 27=misses
rows_plain@ W+116 8=bodies 9=turns 10=stand_ends 11=stands 12=keys 17=plain 18=plain_at 19=plain_n
rows_look@ W+36 0=rules 1=walls 2=worth 3=los 4=states 5=whys 6=ways 7=which 8=world_x 11=stands 12=fresh 14=known 15=wave 16=waits 17=plain 18=plain_at 20=window 21=late
rows_groups@ 1 15=wave
rows_sure@ W+48 9=turns 10=stand_ends 12=fresh 14=known 15=wave 17=plain 23=plans
rows_late@ W+140 0=rules 1=walls 2=worth 3=los 4=states 5=whys 6=ways 7=which 8=world_x 9=turns 11=stands 13=open 14=known 15=wave 16=waits 17=plain 18=plain_at 19=wide 20=window 21=late 22=later
rows_groups@ 1 15=wave
rows_mix@ W+60 9=turns 10=stand_ends 13=open 14=known 15=wave 17=plain 20=tiny 23=plans
rows_wide@ W+72 9=turns 10=stand_ends 14=known 15=wave 17=plain 19=wide 20=tiny 23=plans
rows_groups@ 1 15=wave
rows_tiny@ W+164 14=known 15=wave 20=tiny 23=plans
rows_later@ W+152 2=worth 5=whys 7=which 14=known 15=wave 16=waits 20=window 22=later
rows_rest@ W+36 0=rules 4=states 5=whys 7=which 8=world_x 10=stand_ends 11=stands 15=wave 16=waits 17=plain 18=plain_at 23=plans 24=goes 25=rest";

/// Why one could not be worked out when there was no room for its way to stand, or not in that pass (`F_NO_ROOM`).
const NO_ROOM: u32 = 1 << 21;
/// Words of `Rows` that `ends.metal` keeps for itself.
const W_ALL: usize = 50;
const W_AGAIN: usize = 54;
const W_BACK: usize = 59;
const W_NEXT: usize = 60;

/// What the last ticks came to so far: how many, games solved, ways to stand made, and those the CPU had to work out.
#[derive(Clone, Copy, Default, Debug)]
pub struct Ends {
    pub all: u32,
    pub games: u32,
    pub stands: u32,
    pub back: u32,
}

impl LastGpu {
    /// Room for all of it, and nothing known yet.
    pub(crate) fn ends_open(&mut self) {
        for (_, b, n) in BUFS.iter().chain(&MORE).filter(|b| b.2 > 0) {
            self.buf_of::<u8>(0, *b, *n);
        }
        let mut runs = Vec::new();
        let of = |name: &str| BUFS.iter().chain(&MORE).find(|b| b.0 == name).unwrap_or_else(|| panic!("no buffer {name}")).1;
        for l in RUNS.lines() {
            let mut w = l.split(' ');
            let (k, n) = (kernel(w.next().unwrap()), w.next().unwrap());
            let n = match n.split_once('+') {
                Some(("W", at)) => told_in(ROWS, at.parse().unwrap()),
                Some(("T", at)) => told_in(TRIP, at.parse().unwrap()),
                _ => n.parse().unwrap(),
            };
            runs.push((k, n, w.map(|p| p.split_once('=').unwrap()).map(|(p, b)| (p.parse().unwrap(), of(b))).collect::<Vec<(i32, i32)>>()));
        }
        self.ends_runs = runs;
        self.ends_forget();
    }
    /// Forgets all ways to stand and all games (nothing may be on its way).
    fn ends_forget(&mut self) {
        self.forget_lists();
        self.buf_of::<u32>(0, PLAIN_AT, SLOTS).fill(0);
        self.buf_of::<[u32; 4]>(0, GAMES, KNOWN).fill([0; 4]);
        self.buf_of::<u32>(0, PLAIN_N, 2).copy_from_slice(&[0, WORDS as u32]);
        let h = self.buf_of::<u32>(0, 46, 8);
        (h[3], h[4], h[7]) = (1 << 21, 1 << 24, 1 << 25);
        let w = self.buf_of::<u32>(0, ROWS, 64);
        w[..50].fill(0);
        w[1..5].copy_from_slice(&[ENDS as u32, ENDS as u32, ENDS as u32, KNOWN as u32 - 1]);
        w[22] = ENDS as u32;
        w[63] = ENDS as u32;
        let t = self.buf_of::<u32>(0, TRIP, 96);
        t.fill(0);
        (t[22], t[23], t[25], t[38], t[39]) = (PAIRS as u32, ANY as u32, SLOTS as u32 - 1, 2 * STANDS as u32, ASKS as u32 - 1);
    }
    /// Before a solve, and before each of its commits: is there room, or all to be forgotten? (It takes no time against what filled it.)
    pub(crate) fn ends_ready(&mut self, first: bool) {
        if self.ends_runs.is_empty() {
            self.ends_open();
        }
        let h: [u32; 8] = self.buf_of::<u32>(0, 46, 8).try_into().unwrap();
        let words = self.buf_of::<u32>(0, PLAIN_N, 2)[0] as usize;
        let games = self.buf_of::<u32>(0, ROWS, 64)[W_ALL + 1];
        self.ends_games += games - self.ends.games;
        self.ends.games = games;
        if h[0] > 3 << 19 || h[1] > 3 << 22 || h[5] > 3 << 23 || h[2] > 3 << 16 || h[6] > 3 << 16 || words > WORDS / 4 * 3 || self.ends_games as usize > KNOWN / 2 {
            self.ends_games = 0;
            self.ends_forget();
        }
        if first {
            self.buf_of::<u32>(0, ROWS, 64)[W_ALL..63].fill(0);
            self.ends = Default::default();
        }
    }
    /// The next last ticks that were met.
    pub(crate) fn ends_part(&self, l: &mut Vec<u32>) {
        let mut at: [i32; 31] = std::array::from_fn(|k| k as i32);
        for p in l.chunks(2).filter(|p| p[0] >> 31 == 1) {
            at[(p[0] & 0xFF) as usize] = p[1] as i32;
        }
        let was = at;
        fn run(l: &mut Vec<u32>, at: &mut [i32; 31], k: u32, n: u32, put: &[(i32, i32)]) {
            for (p, b) in put {
                if at[*p as usize] != *b {
                    at[*p as usize] = *b;
                    l.extend([at_place(*p), *b as u32]);
                }
            }
            l.extend([k, n]);
        }
        let these = told_in(ROWS, 4 * 56);
        run(l, &mut at, kernel("ends_count%"), 1, &[(27, ROWS)]);
        run(l, &mut at, kernel("ends_load%"), these, &[(6, 128), (7, 129), (8, 130), (9, 131), (10, 132), (11, 161), (12, AGAIN), (27, ROWS)]);
        for (k, n, put) in &self.ends_runs {
            run(l, &mut at, *k, *n, put);
        }
        // (and all in its place again)
        let mut back: Vec<(i32, i32)> = was.iter().enumerate().map(|(k, b)| (k as i32, *b)).collect();
        let own = back.clone();
        for (p, b) in [(5, 133), (6, 134), (9, 163), (11, BACK), (12, AGAIN), (27, ROWS)] {
            back[p as usize].1 = b;
        }
        run(l, &mut at, kernel("ends_give%"), these, &back);
        for (p, b) in own {
            if at[p as usize] != b {
                l.extend([at_place(p), b as u32]);
            }
        }
    }
    /// After a commit: those the CPU has to work out, and why. (If many had to wait for a way to stand they are done again in the next.)
    pub(crate) fn ends_back(&mut self) -> Vec<[u32; 2]> {
        let w = self.buf_of::<u32>(0, ROWS, 64);
        let n = (w[W_BACK] as usize).min(ENDS_CPU);
        w[W_BACK] = 0;
        let mut back = self.buf_of::<[u32; 2]>(0, BACK, ENDS_CPU)[..n].to_vec();
        if back.iter().filter(|b| b[1] == NO_ROOM).count() > 64 {
            let again: Vec<u32> = back.iter().filter(|b| b[1] == NO_ROOM).map(|b| b[0]).take(ENDS).collect();
            self.buf_of::<u32>(0, AGAIN, ENDS)[..again.len()].copy_from_slice(&again);
            w[W_AGAIN] = again.len() as u32;
            let mut k = 0;
            back.retain(|b| {
                k += (b[1] == NO_ROOM) as usize;
                b[1] != NO_ROOM || k > ENDS
            });
        }
        // (how far the passes have come: some may be left for the next commit)
        let (all, stands) = (w[W_ALL], w[W_ALL + 2]);
        (self.ends.all, self.ends.stands) = (all, stands);
        self.ends.back += back.len() as u32;
        back
    }
    /// Are there last ticks nobody has looked at yet?
    pub(crate) fn ends_open_yet(&self, lasts: u32) -> bool {
        let w = self.buf_of::<u32>(0, ROWS, 64);
        w[W_NEXT] < lasts || w[W_AGAIN] > 0
    }
}
