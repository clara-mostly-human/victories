//! Whole games in waves on the GPU (`victris_gpu::wave`): what the CPU does for them. With `check` it follows
//! every new position with the engine and the store's own fingerprint and names what differs.

use super::shelf::Shelf;
use super::*;
use crate::store::SYMS;
use std::sync::atomic::Ordering;
use victris_gpu::wave::{code, is_shot, turn, unaimed, used_gun, Room, WvState};

fn lead(s: &State, x: usize) -> i32 {
    counts(s.fighters[x].hp) - counts(s.fighters[1 - x].hp)
}

/// A position to be worked out for seat `x`.
pub struct Given<'a> {
    pub e: &'static Engine,
    pub win: &'a Window<'static>,
    pub s: State,
    pub x: usize,
    /// Only whether it is worth that. All of those solved together have one, or none.
    pub goal: Option<f32>,
}
impl Given<'_> {
    /// Do these bounds, `near` from the truth at most, say all that is asked?
    pub fn settled(&self, v: &[f32; 2], near: f32) -> bool {
        v[1] - v[0] <= 2.0 * near || self.goal.is_some_and(|g| v[0] >= g - near || v[1] <= g + near)
    }
}

#[derive(Default, Clone, Debug)]
pub struct Went {
    pub waves: u32,
    pub gpu_ms: f64,
    pub secs: f64,
    /// (of those: until the GPU was open, waiting for it and in how many trips, last ticks on the CPU, lists of turns)
    pub ms: [f64; 5],
    /// positions met, by ticks to go, and cells played there
    pub nodes: [u64; 17],
    pub cells: [u64; 17],
    pub worked: [u64; 17],
    pub told: victris_gpu::wave::Told,
    /// positions the engine and the GPU don't agree on, their fingerprints, gains
    pub wrong: [u64; 3],
    pub checked: u64,
    /// positions that were known with a tick less
    pub hinted: u64,
    /// new positions the shelf had something of, those of them it had the answer of, and what went into it: positions, and those solved
    /// (and those it had deeper, and only shallower)
    pub had: [u64; 4],
    pub kept: [u64; 2],
    /// lists of turns that are not the same, and turns in them
    pub lists: usize,
    pub turns: u32,
    /// last ticks looked at here too, and those that are not the same on the GPU; the chances behind them, added up, there and here;
    /// and why some were left to the CPU
    pub ends: [u64; 2],
    pub chances: [f64; 2],
    pub whys: std::collections::BTreeMap<u32, u64>,
    pub last: victris_gpu::ends::Ends,
    /// lists made in this solve, and those looked at again that were not the ones the CPU has there
    pub made: u64,
    pub lists_checked: [u64; 2],
    /// With `Hints::stream`: positions known from the solve before, and first positions of that that go on; those kept for the next; ms for both;
    /// and, if it ended for want of room, how much of each kind was used (`wave_used`).
    pub carried: (usize, usize),
    pub left: usize,
    pub carry_ms: [f64; 2],
    pub short: Option<[f32; 8]>,
    /// how many were solved after how many waves, ms on the GPU and ms in all
    pub when: Vec<[u32; 4]>,
}

/// What the CPU still does.
pub struct By<'a> {
    /// what a last tick is worth to the seat of position `i`
    /// (and how likely its plan and the other's are on each tile: `one_tick_chances`)
    pub last: &'a dyn Fn(usize, &State) -> (f64, [[u16; 121]; 2]),
    /// a side's turns with so many ticks to go, and a number for the list
    pub turns: &'a (dyn Fn(usize, &State, usize, u32) -> Vec<RawTurn> + Sync),
    pub key: &'a dyn Fn(usize, &State, usize, u32) -> u128,
    /// follows every position with the engine and the store's own fingerprint too
    pub check: bool,
}

/// The lists there are on the GPU: by world, ticks to go and the list's number, where it begins and how long it is.
#[derive(Default)]
struct Lists {
    at: HashMap<(u32, u32, u128), (u32, u16, u16)>,
    used: u32,
}
impl Lists {
    fn put(&mut self, gpu: &mut LastGpu, by: &By, g: &Given, i: usize, node: u32, w: u32, s: &State, r: u32, most: usize) -> Result<(), String> {
        let (mut list, mut nt, mut few) = ([0; 2], [0; 2], [0; 2]);
        for z in 0..2 {
            let seat = if z == 0 { g.x } else { 1 - g.x };
            let k = (w, r, (by.key)(i, s, seat, r));
            let v = match self.at.get(&k) {
                Some(v) => *v,
                None => {
                    let l: Option<Vec<u32>> = (by.turns)(i, s, seat, r).iter().map(|t| code(g.e, t)).collect();
                    let l = l.ok_or("a turn without a number")?;
                    // (first those that aim no shot, and for each body that can shoot what all its shots have in common)
                    let (shots, mut plain): (Vec<u32>, Vec<u32>) = l.into_iter().partition(|t| is_shot(*t));
                    let mut bodies: Vec<u32> = shots.iter().map(|t| unaimed(*t)).collect();
                    bodies.sort_unstable();
                    bodies.dedup();
                    plain.extend(bodies);
                    let few = plain.len() as u16;
                    let l: Vec<u32> = plain.into_iter().chain(shots).collect();
                    if self.used as usize + l.len() > most || l.len() > 65535 {
                        return Err(format!("no room for the lists: {} turns", self.used));
                    }
                    gpu.wave_turns(self.used, &l);
                    let v = (self.used, l.len() as u16, few);
                    self.used += l.len() as u32;
                    self.at.insert(k, v);
                    v
                }
            };
            (list[z], nt[z], few[z]) = v;
        }
        gpu.wave_lists(node, list, nt, few);
        Ok(())
    }
}

/// What a solve with a tick less came to, by position and the store's fingerprint: what it is likely to be worth, and the
/// turns of each side's mix.
type Known = HashMap<(usize, u128), (f32, [Vec<u32>; 2])>;
#[derive(Default)]
pub struct Hints {
    known: Known,
    /// or, after a solve in whole waves, the number of that: the GPU has kept it
    of: u64,
    /// `Some`: solves in whole waves go on from what the last one with as many ticks left (`Carry`), and each ends when its room is nearly used up,
    /// or as soon as no more than `enough` of its first positions are left.
    pub stream: Option<Stream>,
}
#[derive(Default)]
pub struct Stream {
    pub enough: usize,
    /// It also ends as soon as fewer positions than this are worked on in a wave (0: never), once it was twice as many or 100 waves have gone: a
    /// wave has its price with nothing in it (2.4 ms on the M5 Air), so others are to come in then.
    pub thin: f32,
    /// The next solve begins from what was found with fewer ticks before this one, too: that stays.
    pub hold: bool,
    /// of the room: what the positions that are kept may take up
    pub share: f32,
    pub left: victris_gpu::wave::Carry,
    /// (the maps and rules they belong to, by number)
    pub worlds: Vec<usize>,
    /// after a solve: did it end by itself, with all it knows kept for the next one?
    pub sound: bool,
    /// and for which of its first positions, and how much of the room for positions that takes
    pub goes_on: Vec<bool>,
    pub full: f32,
}

/// A position as it stands (the store's fingerprint is the same for its pictures too, and there the turns point elsewhere).
fn stands(e: &victris_engine::Engine, s: &State, x: usize) -> Option<u128> {
    let w = WvState::of(e, s, 0, x)?;
    let b = unsafe { std::slice::from_raw_parts(&w as *const WvState as *const u8, std::mem::size_of::<WvState>()) };
    let mut h = [0x9E37_79B9_7F4A_7C15u64, 0xC2B2_AE3D_27D4_EB4F];
    for c in b.chunks(8) {
        let mut v = [0u8; 8];
        v[..c.len()].copy_from_slice(c);
        for (k, h) in h.iter_mut().enumerate() {
            *h = (h.rotate_left(27) ^ u64::from_le_bytes(v)).wrapping_mul([0x9E37_79B9_7F4A_7C15, 0xD6E8_FEB8_6659_FD93][k]);
            *h ^= *h >> 29;
        }
    }
    Some((h[0] as u128) << 64 | h[1] as u128)
}

/// By what a position is known on the shelf, and in which picture: WAVE_SHELF_NAME=1 by all that can matter to it in the next 8 ticks,
/// whatever the ticks to go; else by what can in those (`own`).
fn called(g: &Given, s: &State, own: (u128, usize)) -> (u128, usize) {
    if !std::env::var("WAVE_SHELF_NAME").is_ok_and(|v| v == "1") {
        return own;
    }
    let (k, sym) = g.win.key(s, g.x, 8);
    (k, SYMS.iter().position(|y| *y == sym).unwrap())
}
/// What the shelf has of a position with `r` ticks to go. 0: for as many; 1: for more, which is taken as it is (WAVE_SHELF_DEEP=0: only
/// the turns); 2: for less, of which only the turns are of use.
fn from_shelf(shelf: &Shelf, g: &Given, s: &State, r: u32, own: (u128, usize), v: [f32; 2]) -> Option<(victris_gpu::wave::Known, usize)> {
    let (name, pic) = called(g, s, own);
    let (d, mut k) = shelf.get(g.e, name, [s.fighters[g.x].pos, s.fighters[1 - g.x].pos], pic)?;
    super::shelf::repicture(&mut k, pic, own.1);
    let way = match d as u32 {
        d if d == r => 0,
        d if d > r => 1,
        _ => 2,
    };
    if way == 2 || way == 1 && std::env::var("WAVE_SHELF_DEEP").is_ok_and(|v| v == "0") {
        k.plans = [None, None];
        k.v = v;
        k.ests = [-20000.0, 20000.0];
    } else if way == 1 {
        k.v = k.v.map(|w| w.clamp(v[0], v[1]));
        for p in k.plans.iter_mut().flatten() {
            p.on.truncate(r as usize);
        }
    }
    Some((k, way))
}

/// Is there anything in the air that a position is known without?
fn aired(s: &State, frost: bool) -> bool {
    s.n_projectiles > 0 || (frost && s.n_areas > 0)
}

/// Puts what is known of a position from before to a new one.
fn know(gpu: &mut LastGpu, lists: &Lists, by: &By, g: &Given, i: usize, node: u32, w: u32, s: &State, r: u32, k: &victris_gpu::wave::Known) {
    let l = [0, 1].map(|z| {
        let (at, n, _) = lists.at[&(w, r, (by.key)(i, s, if z == 0 { g.x } else { 1 - g.x }, r))];
        gpu.wave_list(at, n)
    });
    let exact = [0, 1].map(|z| k.plans[z].iter().flat_map(|p| &p.turns).filter_map(|(t, p)| l[z].iter().position(|k| k == t).map(|k| (k as u16, *p))).collect::<Vec<_>>());
    gpu.wave_know(node, r, k, &exact);
    let on = [0, 1].map(|z| {
        let mut to: Vec<u16> = k.guess[z].iter().filter_map(|t| l[z].iter().position(|k| k == t).or_else(|| l[z].iter().position(|k| k & 255 == t & 255))).map(|k| k as u16).collect();
        to.sort_unstable();
        to.dedup();
        to
    });
    gpu.wave_guess(node, &on);
}

fn hint(gpu: &mut LastGpu, lists: &Lists, by: &By, hints: &Known, g: &Given, i: usize, node: u32, w: u32, s: &State, r: u32) -> bool {
    let known = stands(g.e, s, g.x).and_then(|k| hints.get(&(i, k)));
    let Some((est, guess)) = known.or_else(|| hints.get(&(i, g.win.key(s, g.x, r - 1).0))) else { return false };
    let on = [0, 1].map(|z| {
        let seat = if z == 0 { g.x } else { 1 - g.x };
        let (at, n, _) = lists.at[&(w, r, (by.key)(i, s, seat, r))];
        let l = gpu.wave_list(at, n);
        let mut to: Vec<u16> = guess[z].iter().filter_map(|t| l.iter().position(|k| k == t).or_else(|| l.iter().position(|k| k & 127 == t & 127)).map(|k| k as u16)).collect();
        to.sort_unstable();
        to.dedup();
        to
    });
    gpu.wave_hint(node, *est, &on);
    true
}

impl Went {
    fn run(&mut self, gpu: &mut LastGpu, l: &[u32]) -> Result<(), String> {
        let t = Instant::now();
        self.gpu_ms += gpu.wave_run(l)?;
        self.ms[1] += t.elapsed().as_secs_f64() * 1e3;
        self.ms[2] += 1.0;
        Ok(())
    }
}

/// GPUs that were opened and are not in use: opening one and making its room takes 0.3 s.
static OPEN: std::sync::Mutex<Vec<LastGpu>> = std::sync::Mutex::new(Vec::new());

/// For each position a floor and a ceiling.
pub fn solve(all: &[Given], depth: u32, eps: f32, most: u32, tries: u32, room: Room, by: &By, hints: &mut Hints, shelf: Option<&mut Shelf>) -> Result<(Vec<[f32; 2]>, Went), String> {
    let t0 = Instant::now();
    let kill = KILL.load(Ordering::Relaxed);
    let kept = OPEN.lock().unwrap().pop().filter(|g| g.kill == kill);
    let mut gpu = match kept {
        Some(g) => g,
        None => LastGpu::open()?,
    };
    gpu.kill = kill;
    // (WAVE_WHOLE=0, or for what only that way can do: the CPU follows every position)
    let set = |v: &str| std::env::var(v).is_ok();
    let step = by.check || shelf.is_some() || std::env::var("WAVE_WHOLE").is_ok_and(|v| v == "0") || ["WAVE_DUMP", "WAVE_TREE", "WAVE_PROVE"].iter().any(|v| set(v)) || std::env::var("WAVE_ENDS").is_ok_and(|v| v != "1");
    let r = if step { solve_on(&mut gpu, t0, all, depth, eps, most, tries, room, by, hints, shelf) } else {
        // (WAVE_THREADS: that make lists)
        let threads: usize = std::env::var("WAVE_THREADS").map_or(4, |v| v.parse().unwrap());
        std::thread::scope(|on| {
            let makers = Makers::new(on, by.turns, all.iter().map(|g| (g.e, g.s.clone())).collect(), threads);
            solve_whole(&mut gpu, t0, all, depth, eps, most, tries, room, by, hints, &makers)
        })
    };
    if r.is_ok() {
        OPEN.lock().unwrap().push(gpu);
    }
    r
}
#[allow(clippy::too_many_arguments)]
fn solve_on(gpu: &mut LastGpu, t0: Instant, all: &[Given], depth: u32, eps: f32, most: u32, tries: u32, room: Room, by: &By, hints: &mut Hints, mut shelf: Option<&mut Shelf>) -> Result<(Vec<[f32; 2]>, Went), String> {
    gpu.depth = depth;
    gpu.ends = Default::default();
    gpu.wave_lists_ready(room.turns, false);
    gpu.wave_ends_ready(true);
    let mut wins = Windows::default();
    let mut there = Vec::new();
    for g in all {
        let w = world(gpu, &mut wins, g.e, g.win).ok_or("a world the GPU does not hold")?;
        let s = WvState::of(g.e, &g.s, w, g.x).ok_or("a position the GPU does not hold")?;
        there.push((s, g.win.key(&g.s, g.x, depth).0));
    }
    // (WAVE_FULL=1, with 2 ticks to go: every pair of turns played by the engine, and what its last tick is worth to the CPU)
    if depth == 2 && std::env::var("WAVE_FULL").is_ok() {
        for (i, g) in all.iter().enumerate() {
            let l = [g.x, 1 - g.x].map(|seat| (by.turns)(i, &g.s, seat, 2));
            for t in &l[1] {
                let mut v: Vec<(f64, RawTurn)> = l[0]
                    .iter()
                    .map(|m| {
                        let mut st = g.s;
                        let mut two = [RawTurn::IDLE; 2];
                        (two[g.x], two[1 - g.x]) = (*m, *t);
                        g.e.step(&mut st, &two);
                        ((by.last)(i, &st).0 + (lead(&st, g.x) - lead(&g.s, g.x)) as f64, *m)
                    })
                    .collect();
                v.sort_by(|a, b| b.0.total_cmp(&a.0));
                eprintln!("FULL against {t:?}: {} turns, the best {:?}", v.len(), &v[..v.len().min(4)]);
            }
        }
    }
    gpu.wave_open(room, &there, depth, eps, tries);
    let mut lists = Lists::default();
    for (i, g) in all.iter().enumerate() {
        lists.put(gpu, by, g, i, i as u32, there[i].0.world as u32, &g.s, depth, room.turns)?;
        hint(gpu, &lists, by, &hints.known, g, i, i as u32, there[i].0.world as u32, &g.s, depth);
        let pic = SYMS.iter().position(|y| *y == g.win.key(&g.s, g.x, depth).1).unwrap();
        if let Some(k) = shelf.as_ref().filter(|_| !std::env::var("WAVE_SHELF_ROOT").is_ok_and(|v| v == "0")).and_then(|l| from_shelf(l, g, &g.s, depth, (there[i].1, pic), [-1000.0, 1000.0])).filter(|k| k.1 != 2).map(|k| k.0) {
            know(gpu, &lists, by, g, i, i as u32, there[i].0.world as u32, &g.s, depth, &k);
        }
    }
    let mut went = Went::default();
    went.ms[0] = t0.elapsed().as_secs_f64() * 1e3;
    // (whose map and rules, and the position)
    let mut seen: HashMap<u32, (usize, State)> = all.iter().enumerate().map(|(i, g)| (i as u32, (i, g.s))).collect();
    let mut first = true;
    // (WAVE_ENDS: 0 the last ticks are worked out here, 1 on the GPU, 2 on both, to compare)
    let ends_on: u32 = std::env::var("WAVE_ENDS").map_or(1, |v| v.parse().unwrap());
    let mut left_over: std::collections::HashSet<u32> = Default::default();
    let tree = std::env::var("WAVE_TREE").ok();
    let frost = gpu.wave_frost();
    // (WAVE_SHELF_ALL=1: those with something in the air too)
    let since: u32 = std::env::var("WAVE_SHELF_FROM").map_or(0, |v| v.parse().unwrap());
    let use_of: u32 = std::env::var("WAVE_SHELF_USE").map_or(0, |v| v.parse().unwrap());
    let all_kept = std::env::var("WAVE_SHELF_ALL").is_ok_and(|v| v == "1");
    let mut ends: Vec<(u32, victris_gpu::GState, u32)> = Vec::new();
    let (dump, mut most_kept) = (std::env::var("WAVE_DUMP").ok(), 0);
    // (how often what is asked for is gone through before the tick above goes on: with two ticks to go, and with more)
    let rounds: Vec<u32> = std::env::var("WAVE_ROUNDS").unwrap_or("2,1".into()).split(',').map(|v| v.parse().unwrap()).collect();
    // (waves in a row in which nothing was played: all is known that can be)
    let mut idle = 0;
    while went.waves < most && idle < 5 {
        let l = gpu.wave_reset();
        went.run(gpu, &l)?;
        if gpu.wave_layer(depth)[0] == 0 {
            break;
        }
        went.waves += 1;
        let before = went.cells.iter().sum::<u64>();
        // Down through the ticks and back up, and what is below a tick more than once before that goes on: what it asks for is to be
        // known as well as it wants it.
        let mut left = vec![1u32; depth as usize + 1];
        let mut r = depth;
        loop {
            let l = gpu.wave_begin(r);
            went.run(gpu, &l)?;
            let mut kept: Vec<victris_gpu::GState> = Vec::new();
            let mut whose: Vec<u32> = Vec::new();
            let mut worth: Vec<f32> = Vec::new();
            while gpu.wave_left() > 0 {
                let mut l = gpu.wave_part(r);
                let there_too = r == 2 && ends_on > 0 && dump.is_none() && tree.is_none();
                if there_too {
                    gpu.wave_ends_ready(false);
                    gpu.wave_ends_part(&mut l);
                }
                went.run(gpu, &l)?;
                let mut born = Vec::new();
                if there_too {
                    // (some may wait for ways to stand, and there is only so much room at once; what the GPU can not work out is for here)
                    let mut back = Vec::new();
                    loop {
                        let (b, more) = gpu.wave_ends_back();
                        back.extend(b);
                        if !more {
                            break;
                        }
                        gpu.wave_ends_ready(false);
                        let mut l = gpu.wave_places(r);
                        gpu.wave_ends_part(&mut l);
                        went.run(gpu, &l)?;
                    }
                    left_over = back.iter().map(|b| b[0]).collect();
                    born = gpu.wave_born(r);
                    if ends_on == 2 || by.check {
                        for b in &back {
                            *went.whys.entry(b[1]).or_insert(0) += 1;
                        }
                    } else {
                        born.retain(|b| left_over.contains(&b.node));
                    }
                } else {
                    born.extend(gpu.wave_born(r));
                }
                for b in born {
                    let (i, from) = &seen[&b.from];
                    let (g, i) = (&all[*i], *i);
                    let mut st = *from;
                    let mut t = [RawTurn::IDLE; 2];
                    t[g.x] = turn(g.e, b.turns[0]);
                    t[1 - g.x] = turn(g.e, b.turns[1]);
                    g.e.step(&mut st, &t);
                    used_gun(g.e, &mut st, g.x, b.turns[0]);
                    used_gun(g.e, &mut st, 1 - g.x, b.turns[1]);
                    if b.bare {
                        st.n_projectiles = 0;
                        if frost {
                            st.n_areas = 0;
                        }
                    }
                    if by.check {
                        let mine = gpu.wave_state(b.node);
                        let gain = lead(&st, g.x) - lead(from, g.x);
                        let right = WvState::of(g.e, &st, mine.world as u32, g.x);
                        let bad = [right.is_none_or(|w| !w.same(&mine)), g.win.key(&st, g.x, r - 1).0 != b.key, gain != b.gain as i32];
                        went.checked += 1;
                        for (n, b) in went.wrong.iter_mut().zip(bad) {
                            *n += b as u64;
                        }
                        if bad.contains(&true) && first {
                            first = false;
                            eprintln!("WRONG {bad:?} at {} ticks: {:?}\nfrom {from:?}\nturns {t:?}\nengine {right:?}\ngpu {mine:?}", r - 1, b);
                        }
                    }
                    if r == 2 {
                        if dump.is_some() {
                            kept.push(victris_gpu::to_g(&st).unwrap());
                            whose.push(there[i].0.world as u32 | (g.x as u32) << 8 | 1 << 9);
                        }
                        if tree.is_some() {
                            ends.push((b.node, victris_gpu::to_g(&st).unwrap(), there[i].0.world as u32 | (g.x as u32) << 8 | 1 << 9));
                        }
                        let t = Instant::now();
                        let (v, on) = (by.last)(i, &st);
                        let on_here = &on;
                        went.ms[3] += t.elapsed().as_secs_f64() * 1e3;
                        let v = v as f32;
                        if there_too && (ends_on == 2 || by.check) && !left_over.contains(&b.node) {
                            // (what the GPU has made of it stays, and is only looked at)
                            let u = gpu.wave_bounds(b.node);
                            let on = gpu.wave_chances(b.node);
                            went.ends[0] += 1;
                            if u[0] > v + 1.1e-3 || u[1] < v - 1.1e-3 || u[1] - u[0] > 1.1e-3 {
                                went.ends[1] += 1;
                                if went.ends[1] < 5 {
                                    eprintln!("LAST TICK {v} here, {u:?} on the GPU: {st:?} {:?}", gpu.wave_state(b.node));
                                }
                            }
                            for z in 0..2 {
                                let sum = |l: &[u16]| l.iter().map(|p| *p as f64 / 43690.0).sum::<f64>();
                                went.chances[0] += sum(&on[z][..225]);
                                went.chances[1] += on_here[z].iter().map(|p| *p as f64 / 65535.0).sum::<f64>();
                            }
                            continue;
                        }
                        gpu.wave_on(b.node, on, may_power(g, &st));
                        if dump.is_some() {
                            worth.push(v + lead(&st, g.x) as f32);
                        }
                        gpu.wave_set(b.node, [v, v]);
                    } else {
                        let t = Instant::now();
                        lists.put(gpu, by, g, i, b.node, there[i].0.world as u32, &st, r - 1, room.turns)?;
                        went.ms[4] += t.elapsed().as_secs_f64() * 1e3;
                        let known = match (&shelf, depth >= since && (b.bare || !aired(&st, frost) || all_kept)) {
                            (Some(shelf), true) => from_shelf(shelf, g, &st, r - 1, (b.key, gpu.wave_state(b.node).pic as usize), gpu.wave_bounds(b.node)).map(|(k, way)| {
                                went.had[way + 1] += (way > 0) as u64;
                                k
                            }),
                            _ => None,
                        };
                        // (WAVE_SHELF_USE: for trials. 1 only those solved, 2 not what each side could hope for, 4 not their turns)
                        let known = known.filter(|k| use_of & 1 == 0 || k.v[1] - k.v[0] <= 2.0 * eps * (1.0 + 0.8 * (r as f32 - 3.0))).map(|mut k| {
                            if use_of & 2 != 0 {
                                k.ests = [-20000.0, 20000.0];
                            }
                            if use_of & 4 != 0 {
                                k.guess = Default::default();
                            }
                            k
                        });
                        if let Some(k) = known {
                            know(gpu, &lists, by, g, i, b.node, there[i].0.world as u32, &st, r - 1, &k);
                            went.had[0] += 1;
                            went.had[1] += (k.v[1] - k.v[0] <= 2.0 * eps * (1.0 + 0.8 * (r as f32 - 3.0))) as u64;
                            seen.insert(b.node, (i, st));
                            continue;
                        }
                        went.hinted += hint(gpu, &lists, by, &hints.known, g, i, b.node, there[i].0.world as u32, &st, r - 1) as u64;
                        seen.insert(b.node, (i, st));
                    }
                }
                let mut l = gpu.wave_link(r);
                l.extend(gpu.wave_next(r));
                went.run(gpu, &l)?;
            }
            let n = gpu.wave_layer(r);
            went.worked[r as usize] += n[1] as u64;
            went.cells[r as usize] += n[2] as u64;
            went.nodes[r as usize - 1] += n[4] as u64;
            if let (Some(to), true) = (&dump, kept.len() > most_kept) {
                // (WAVE_DUMP=FOLDER: the last ticks of the wave with the most of them, for `rows.metal`)
                most_kept = kept.len();
                let bytes = |p: *const u8, n: usize| unsafe { std::slice::from_raw_parts(p, n) };
                std::fs::write(format!("{to}/states.bin"), bytes(kept.as_ptr() as *const u8, std::mem::size_of_val(&kept[..]))).unwrap();
                std::fs::write(format!("{to}/world_x.bin"), bytes(whose.as_ptr() as *const u8, 4 * whose.len())).unwrap();
                std::fs::write(format!("{to}/worth.bin"), bytes(worth.as_ptr() as *const u8, 4 * worth.len())).unwrap();
                gpu.wave_worlds(to).unwrap();
                eprintln!("dumped {} last ticks", kept.len());
            }
            let l = gpu.wave_ask(r);
            went.run(gpu, &l)?;
            left[r as usize] -= 1;
            if r > 2 && n[1] > 0 {
                r -= 1;
                left[r as usize] = if r == 2 { rounds[0] } else { rounds[1] };
                continue;
            }
            let mut none = n[1] == 0;
            while r <= depth {
                if !none {
                    let l = gpu.wave_up(r);
                    went.run(gpu, &l)?;
                }
                if left[r as usize] > 0 && !none {
                    break;
                }
                none = false;
                r += 1;
            }
            if r > depth {
                break;
            }
        }
        idle = if went.cells.iter().sum::<u64>() == before { idle + 1 } else { 0 };
        went.told = gpu.wave_told();
        went.last = gpu.ends;
        (went.lists, went.turns) = (lists.at.len(), lists.used);
        if went.told.full != 0 {
            return Err(format!("no room: {went:?}"));
        }
        if std::env::var("WAVE_SHOW").is_ok_and(|v| v == "2") {
            for l in (2..=depth).rev().flat_map(|r| gpu.wave_worked(r, 3)) {
                eprintln!("  {l}");
            }
            if went.waves % 10 == 0 || idle == 4 || std::env::var("WAVE_ID").is_ok() {
                eprintln!("{:?}\n{}", all[0].s, gpu.wave_node(0));
                eprintln!("table\n{}", gpu.wave_table(std::env::var("WAVE_ID").map_or(0, |v| v.parse().unwrap())));
            }
        }
        if std::env::var("WAVE_SHOW").is_ok() {
            let v = gpu.wave_bounds(0);
            eprintln!("wave {}: {:?} {:?} {:?} {:?}", went.waves, v, gpu.wave_look(0), gpu.wave_bites(), (1..=depth).rev().map(|r| gpu.wave_layer(r)).collect::<Vec<_>>());
        }
    }
    hints.known.clear();
    hints.of = 0;
    for (w, k, v) in gpu.wave_lasts() {
        for i in (0..all.len()).filter(|i| there[*i].0.world == w) {
            hints.known.insert((i, k), (v, [Vec::new(), Vec::new()]));
        }
    }
    for (n, (i, s)) in &seen {
        if let Some(p) = gpu.wave_plan(*n) {
            let r = depth - (s.tick - all[*i].s.tick) as u32;
            if let Some(k) = stands(all[*i].e, s, all[*i].x) {
                hints.known.insert((*i, k), p.clone());
            }
            hints.known.insert((*i, all[*i].win.key(s, all[*i].x, r).0), p);
        }
    }
    if let Some(shelf) = &mut shelf {
        for (n, (i, s)) in &seen {
            let (g, r) = (&all[*i], depth - (s.tick - all[*i].s.tick) as u32);
            // (of those asked for themselves it is not known where the plan stands: kept as they are)
            if r < 2 || !(all_kept || *n < all.len() as u32 || !aired(s, frost)) {
                continue;
            }
            let Some(k) = gpu.wave_known(*n, r) else { continue };
            let done = k.v[1] - k.v[0] <= 2.0 * eps * (1.0 + 0.8 * (r as f32 - 2.0));
            let pic = if *n < all.len() as u32 { SYMS.iter().position(|y| *y == g.win.key(s, g.x, r).1).unwrap() } else { gpu.wave_state(*n).pic as usize };
            let (name, to) = called(g, s, (gpu.wave_key(*n), pic));
            let mut k = k;
            super::shelf::repicture(&mut k, pic, to);
            if shelf.put(g.e, name, &k, [s.fighters[g.x].pos, s.fighters[1 - g.x].pos], to, r as u8, 2.0 * eps * (1.0 + 0.8 * (r as f32 - 2.0))) {
                went.kept[0] += 1;
                went.kept[1] += done as u64;
            }
        }
        shelf.save().map_err(|e| e.to_string())?;
    }
    // (WAVE_TREE=FOLDER: the whole solved game of the last depth)
    if let Some(to) = tree {
        ends.sort_by_key(|e| std::cmp::Reverse(e.0));
        let raw = |p: *const u8, n: usize| unsafe { std::slice::from_raw_parts(p, n) };
        let (s, w): (Vec<victris_gpu::GState>, Vec<u32>) = ends.iter().map(|e| (e.1, e.2)).unzip();
        std::fs::write(format!("{to}/lasts_gstates.bin"), raw(s.as_ptr() as *const u8, std::mem::size_of_val(&s[..]))).unwrap();
        std::fs::write(format!("{to}/lasts_world_x.bin"), raw(w.as_ptr() as *const u8, 4 * w.len())).unwrap();
        gpu.wave_tree(&to).unwrap();
    }
    // (WAVE_PROVE=FILE:R:N : up to N positions with R ticks to go that more is known of than what holds for every plan, with that; R 0:
    // any. To be solved by the CPU, `prove.sh`)
    if let Ok(v) = std::env::var("WAVE_PROVE") {
        let v: Vec<&str> = v.split(':').collect();
        let (want, most): (u32, usize) = (v[1].parse().unwrap(), v[2].parse().unwrap());
        let mut found: Vec<(u32, usize, State, u32, [f32; 2])> = seen.iter().map(|(n, (i, s))| (*n, *i, *s, depth - (s.tick - all[*i].s.tick) as u32, gpu.wave_bounds(*n))).filter(|f| f.0 >= all.len() as u32 && f.3 >= 2 && (want == 0 || f.3 == want) && gpu.wave_known(f.0, f.3).is_some()).collect();
        // (some of everywhere)
        found.sort_by_key(|f| f.0.wrapping_mul(0x9E37_79B9));
        found.truncate(most);
        let (mut out, mut one) = (String::new(), String::new());
        for (n, i, s, r, b) in found {
            all[i].e.state_json(&s, &mut one);
            out += &format!("{{\"state\":{one},\"us\":{},\"game\":\"n{n}\",\"r\":{r},\"lo\":{},\"hi\":{},\"about\":{:?}}}\n", all[i].x, b[0], b[1], gpu.wave_about(n));
        }
        std::fs::write(v[0], out).unwrap();
    }
    went.told = gpu.wave_told();
    went.secs = t0.elapsed().as_secs_f64();
    Ok(((0..all.len() as u32).map(|i| gpu.wave_bounds(i)).collect(), went))
}

/// The turns of a side as the GPU has them, those that aim no shot first (and for each body that can shoot what all its shots have in
/// common), and how many those are.
fn list_of(turns: &(dyn Fn(usize, &State, usize, u32) -> Vec<RawTurn> + Sync), e: &Engine, i: usize, s: &State, seat: usize, r: u32) -> Option<(Vec<u32>, usize)> {
    let l: Option<Vec<u32>> = turns(i, s, seat, r).iter().map(|t| code(e, t)).collect();
    let (shots, mut plain): (Vec<u32>, Vec<u32>) = l?.into_iter().partition(|t| is_shot(*t));
    let mut bodies: Vec<u32> = shots.iter().map(|t| unaimed(*t)).collect();
    bodies.sort_unstable();
    bodies.dedup();
    plain.extend(bodies);
    let few = plain.len();
    Some((plain.into_iter().chain(shots).collect(), few))
}

/// A list to be made: whose, a position, the seat, ticks to go and the key.
type ToMake = (usize, WvState, usize, u32, u64);
/// Threads that make lists, there for as long as a solve lasts (each keeps what it found out on the way). The one that asks makes lists too.
struct Makers<'a> {
    turns: &'a (dyn Fn(usize, &State, usize, u32) -> Vec<RawTurn> + Sync),
    of: Vec<(&'static Engine, State)>,
    to: Vec<std::sync::mpsc::Sender<std::sync::Arc<Batch>>>,
}
type Made = Option<(Vec<u32>, usize)>;
struct Batch {
    l: Vec<ToMake>,
    next: std::sync::atomic::AtomicUsize,
    made: std::sync::Mutex<(Vec<(usize, Made)>, usize)>,
    done: std::sync::Condvar,
}
impl Batch {
    fn work(&self, turns: &(dyn Fn(usize, &State, usize, u32) -> Vec<RawTurn> + Sync), of: &[(&'static Engine, State)]) {
        let mut done = Vec::new();
        loop {
            let at = self.next.fetch_add(8, Ordering::Relaxed);
            if at >= self.l.len() {
                break;
            }
            for (n, (i, s, seat, r, _)) in self.l.iter().enumerate().skip(at).take(8) {
                done.push((n, list_of(turns, of[*i].0, *i, &s.state(of[*i].0, &of[*i].1), *seat, *r)));
            }
        }
        let mut m = self.made.lock().unwrap();
        m.1 += done.len();
        m.0.extend(done);
        if m.1 == self.l.len() {
            self.done.notify_all();
        }
    }
}
impl<'a> Makers<'a> {
    fn new<'s>(on: &'s std::thread::Scope<'s, 'a>, turns: &'a (dyn Fn(usize, &State, usize, u32) -> Vec<RawTurn> + Sync), of: Vec<(&'static Engine, State)>, threads: usize) -> Makers<'a> {
        let to = (1..threads).map(|_| {
            let (to, from) = std::sync::mpsc::channel::<std::sync::Arc<Batch>>();
            let of = of.clone();
            on.spawn(move || from.into_iter().for_each(|b| b.work(turns, &of)));
            to
        }).collect();
        Makers { turns, of, to }
    }
    fn make(&self, l: Vec<ToMake>) -> (std::sync::Arc<Batch>, Vec<Made>) {
        let b = std::sync::Arc::new(Batch { l, next: Default::default(), made: Default::default(), done: Default::default() });
        for t in self.to.iter().take(b.l.len() / 12) {
            let _ = t.send(b.clone());
        }
        b.work(self.turns, &self.of);
        let mut m = b.made.lock().unwrap();
        while m.1 < b.l.len() {
            m = b.done.wait(m).unwrap();
        }
        let mut made = std::mem::take(&mut m.0);
        drop(m);
        made.sort_unstable_by_key(|m| m.0);
        (b, made.into_iter().map(|m| m.1).collect())
    }
}

/// The same with whole waves on the GPU (`lists.metal`): the CPU makes the lists of turns that are not there yet, and works out the few last
/// ticks the GPU can not.
#[allow(clippy::too_many_arguments)]
fn solve_whole(gpu: &mut LastGpu, t0: Instant, all: &[Given], depth: u32, eps: f32, most: u32, tries: u32, room: Room, by: &By, hints: &mut Hints, makers: &Makers) -> Result<(Vec<[f32; 2]>, Went), String> {
    static SOLVES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    gpu.depth = depth;
    gpu.wave_lists_ready(room.turns, true);
    gpu.wave_ends_ready(true);
    let mut wins = Windows::default();
    let mut there = Vec::new();
    for g in all {
        let w = world(gpu, &mut wins, g.e, g.win).ok_or("a world the GPU does not hold")?;
        let s = WvState::of(g.e, &g.s, w, g.x).ok_or("a position the GPU does not hold")?;
        there.push((s, g.win.key(&g.s, g.x, depth).0));
    }
    // (WAVE_FINER: what a position leads to is worked out that much finer than what is asked of the first ones: for those that stop just short of it)
    gpu.wave_open(room, &there, depth, eps * std::env::var("WAVE_FINER").map_or(1.0, |v| v.parse::<f32>().unwrap()), tries);
    let mut went = Went::default();
    let goals: Vec<f32> = all.iter().filter_map(|g| g.goal).collect();
    if !goals.is_empty() {
        if goals.len() < all.len() {
            return Err("some positions have a goal and some have none".into());
        }
        gpu.wave_goals(&goals);
    }
    // (WAVE_WINDOW=N: so many positions at a time, the next when one is done, each for `most` waves)
    let window: u32 = std::env::var("WAVE_WINDOW").map_or(0, |v| v.parse().unwrap());
    if window > 0 {
        gpu.wave_window(window, most);
    }
    let most = if window > 0 { most * (all.len() as u32).div_ceil(window) + 100 } else { most };
    let near = eps * (1.0 + 0.8 * (depth as f32 - 2.0));
    let mut worlds = Vec::new();
    for (g, t) in all.iter().zip(&there) {
        worlds.resize(worlds.len().max(t.0.world as usize + 1), 0);
        worlds[t.0.world as usize] = g.e as *const _ as usize;
    }
    if let Some(on) = hints.stream.as_mut() {
        on.sound = false;
        if on.worlds != worlds {
            (on.left, on.worlds) = (Default::default(), worlds);
        }
        let t = Instant::now();
        went.carried = gpu.wave_restore(&on.left);
        went.carry_ms[0] = t.elapsed().as_secs_f64() * 1e3;
        if !goals.is_empty() {
            gpu.wave_goals(&goals);
        }
    }
    gpu.wave_begin_from(hints.of);
    // (any position of that map and those rules, seen from the same seat)
    let of_world: HashMap<(u8, u8), usize> = there.iter().enumerate().map(|(i, t)| ((t.0.world, t.0.x), i)).collect();
    let rounds: Vec<u32> = std::env::var("WAVE_ROUNDS").unwrap_or("2,1".into()).split(',').map(|v| v.parse().unwrap()).collect();
    let rounds = [rounds[0], rounds[1]];
    // (WAVE_AT_ONCE: waves in a commit, at the most)
    let at_once: u32 = std::env::var("WAVE_AT_ONCE").map_or(8, |v| v.parse().unwrap());
    // (of each kind of room: what was used before the last waves, and how many those were)
    let (mut used, mut ran) = (gpu.wave_used(&room), 1u32);
    // (how many positions the last waves worked on, each, and the most so far)
    let (mut before, mut most_each) = ((0u32, 0u64), 0f32);
    went.ms[0] = t0.elapsed().as_secs_f64() * 1e3;
    let l = gpu.wave_first();
    went.run(gpu, &l)?;
    let (mut first, mut n) = (true, 1);
    // (WAVE_BESIDE: so many lists or more are made while the GPU goes on)
    let beside: usize = std::env::var("WAVE_BESIDE").map_or(200, |v| v.parse().unwrap());
    // (lists that were made while the last waves ran, and who waits for them)
    let mut sound = vec![[-1000.0f32, 1000.0]; all.len()];
    let mut held: Vec<(std::sync::Arc<Batch>, Vec<Made>)> = Vec::new();
    let mut wait: Vec<victris_gpu::wave::Lack> = Vec::new();
    // (by ticks to go: lists, turns in them, those that aim no shot; and ms: finding out which, making, handing in)
    let mut lists_by: std::collections::BTreeMap<u32, [usize; 3]> = Default::default();
    let mut spent = [0.0f64; 3];
    loop {
        // Lists that are missing.
        let t = Instant::now();
        let mut new_lacks = gpu.wave_lacks();
        let mut to_make: Vec<ToMake> = Vec::new();
        let mut met: std::collections::HashSet<u64> = held.iter().flat_map(|h| h.0.l.iter().map(|m| m.4)).collect();
        for k in &new_lacks {
            let s = gpu.wave_state(k.node);
            let i = of_world[&(s.world, s.x)];
            for z in (0..2).filter(|z| k.side >> z & 1 == 1) {
                if met.insert(k.key[z]) && !gpu.wave_has(k.key[z]) {
                    to_make.push((i, s, if z == 0 { s.x as usize } else { 1 - s.x as usize }, k.r, k.key[z]));
                }
            }
        }
        // Many are made while the next waves run, and those that wait for them go on after: the GPU has other positions meanwhile.
        let later = !first && to_make.len() >= beside;
        let mut made = std::mem::take(&mut held);
        let mut lacks = std::mem::take(&mut wait);
        if !later {
            spent[0] += t.elapsed().as_secs_f64() * 1e3;
            let t = Instant::now();
            made.push(makers.make(std::mem::take(&mut to_make)));
            spent[1] += t.elapsed().as_secs_f64() * 1e3;
            lacks.append(&mut new_lacks);
        }
        let hand = Instant::now();
        for (m, r, l) in made.into_iter().flat_map(|(b, l)| l.into_iter().enumerate().map(move |(n, l)| (b.l[n].4, b.l[n].3, l))) {
            let (l, few) = l.ok_or("a turn without a number")?;
            let c = lists_by.entry(r).or_insert([0; 3]);
            (c[0], c[1], c[2]) = (c[0] + 1, c[1] + l.len(), c[2] + few);
            if !gpu.wave_new_list(m, &l, few, room.turns) {
                went.told = gpu.wave_told();
                return Ok((sound, no_room(gpu, went, hints, t0)));
            }
            went.made += 1;
        }
        let arrived = gpu.wave_arrived(&lacks, first);
        spent[2] += hand.elapsed().as_secs_f64() * 1e3;
        went.ms[4] += t.elapsed().as_secs_f64() * 1e3;
        // Last ticks that are left to the CPU.
        let t = Instant::now();
        let (back, more) = gpu.wave_ends_back();
        for b in &back {
            let s = gpu.wave_state(b[0]);
            let i = of_world[&(s.world, s.x)];
            let g = &all[i];
            let st = s.state(g.e, &g.s);
            let (v, on) = (by.last)(i, &st);
            gpu.wave_on(b[0], on, may_power(g, &st));
            gpu.wave_set(b[0], [v as f32; 2]);
            *went.whys.entry(b[1]).or_insert(0) += 1;
        }
        went.ms[3] += t.elapsed().as_secs_f64() * 1e3;
        went.told = gpu.wave_told();
        went.last = gpu.ends;
        if went.told.full != 0 {
            return Ok((sound, no_room(gpu, went, hints, t0)));
        }
        sound = (0..all.len() as u32).map(|i| gpu.wave_bounds(i)).collect();
        let solved = all.iter().zip(&sound).filter(|(g, v)| g.settled(v, near + 1e-4)).count() as u32;
        if went.when.last().map_or(0, |w| w[0]) < solved {
            went.when.push([solved, went.told.waves, went.gpu_ms as u32, (t0.elapsed().as_secs_f64() * 1e3) as u32]);
        }
        if !first {
            let (idle, done) = gpu.wave_idle();
            let stuck = idle >= 5 && lacks.is_empty() && new_lacks.is_empty() && back.is_empty() && !more;
            if done || went.told.waves >= most || stuck && window == 0 {
                break;
            }
            if hints.stream.as_ref().is_some_and(|on| all.len() - solved as usize <= on.enough) {
                break;
            }
            if let Some(on) = hints.stream.as_ref().filter(|on| on.thin > 0.0) {
                let (sums, waves, _) = gpu.wave_sums();
                let worked: u64 = sums.iter().map(|s| s[0] as u64).sum();
                if waves >= before.0 + 16 {
                    let each = (worked - before.1) as f32 / (waves - before.0) as f32;
                    most_each = most_each.max(each);
                    before = (waves, worked);
                    if each < on.thin && (most_each >= 2.0 * on.thin || waves >= 100) {
                        break;
                    }
                }
            }
            if stuck {
                gpu.wave_give_up();
            }
        }
        first = false;
        n = if lacks.len() + new_lacks.len() > 32 { 1 } else { (2 * n).min(at_once) };
        if hints.stream.is_some() {
            // (never into the middle of a wave that has no room: what is known would be of no use then)
            let now = gpu.wave_used(&room);
            let fits = (1..=n).rev().find(|n| now.iter().zip(&used).all(|(a, b)| a + 1.5 * (a - b) / ran as f32 * *n as f32 <= 0.97));
            let Some(fits) = fits else {
                went.short = Some(now);
                break;
            };
            n = fits;
            (used, ran) = (now, n);
        }
        gpu.wave_ends_ready(false);
        let l = gpu.wave_whole(arrived, n.min(most - went.told.waves), rounds);
        let ms = went.gpu_ms;
        if later {
            gpu.wave_start(&l)?;
            let t = Instant::now();
            held.push(makers.make(to_make));
            went.ms[4] += t.elapsed().as_secs_f64() * 1e3;
            wait = new_lacks;
            let t = Instant::now();
            went.gpu_ms += gpu.wave_wait()?;
            went.ms[1] += t.elapsed().as_secs_f64() * 1e3;
            went.ms[2] += 1.0;
        } else {
            went.run(gpu, &l)?;
        }
        // (a commit is to stay far below what Metal lets run)
        if went.gpu_ms - ms > 400.0 {
            n = 1;
        }
        if std::env::var("WAVE_SHOW").is_ok() {
            eprintln!("waves {}: {:?} {:.1} ms, {} waited for lists, {} last ticks for the CPU, {:?}", gpu.wave_told().waves, gpu.wave_bounds(0), went.gpu_ms - ms, lacks.len() + wait.len(), back.len(), gpu.wave_sums().0.iter().rev().filter(|s| s[0] > 0).collect::<Vec<_>>());
        }
    }
    let (sums, waves, hinted) = gpu.wave_sums();
    went.waves = waves;
    if std::env::var("WAVE_COUNT").is_ok() {
        eprintln!("lists made, by ticks to go: {lists_by:?}; ms to find out which, to make them at once, to hand them in: {spent:.0?}");
        eprintln!("{}", gpu.wave_count());
        eprintln!("{}", gpu.wave_proof());
    }
    // (WAVE_ID=N,N: what is known of those when it is over)
    if let Ok(v) = std::env::var("WAVE_ID") {
        for n in v.split(',').filter_map(|v| v.parse::<u32>().ok()).filter(|n| *n < gpu.wave_counts()[0]) {
            eprintln!("position {n}: {}\n{}", gpu.wave_about(n), gpu.wave_table(n));
        }
    }
    went.hinted = hinted as u64;
    for (r, s) in sums.iter().enumerate() {
        (went.worked[r], went.cells[r], went.nodes[r]) = (s[0] as u64, s[1] as u64, s[2] as u64);
    }
    (went.lists, went.turns) = (gpu.wave_held().0, gpu.wave_held().1 as u32);
    // (WAVE_LISTS=N: every Nth position's lists are made again and compared)
    if let Some(each) = std::env::var("WAVE_LISTS").ok().map(|v| v.parse::<usize>().unwrap()) {
        for n in (0..gpu.wave_counts()[0]).step_by(each) {
            let s = gpu.wave_state(n);
            let i = of_world[&(s.world, s.x)];
            let g = &all[i];
            let st = s.state(g.e, &g.s);
            // (if there are more of that world it is not known which it comes from)
            if there.iter().filter(|t| t.0.world == s.world).count() > 1 {
                continue;
            }
            let r = depth - (st.tick - g.s.tick) as u32;
            for z in 0..2 {
                let (l, few) = gpu.wave_list_at(n, z);
                if l.is_empty() {
                    continue;
                }
                let want = list_of(by.turns, g.e, i, &st, if z == 0 { s.x as usize } else { 1 - s.x as usize }, r).unwrap();
                went.lists_checked[0] += 1;
                if (l, few as usize) != want {
                    went.lists_checked[1] += 1;
                    if went.lists_checked[1] < 4 {
                        eprintln!("LIST of side {z} with {r} ticks to go: {} turns here, {} there ({} {} without a shot): {st:?}", want.0.len(), gpu.wave_list_at(n, z).0.len(), want.1, few);
                    }
                }
            }
        }
    }
    let number = SOLVES.fetch_add(1, Ordering::Relaxed);
    if let Some(on) = hints.stream.as_mut() {
        let t = Instant::now();
        let open: Vec<bool> = all.iter().zip(&sound).map(|(g, v)| !g.settled(v, near + 1e-4)).collect();
        // (what a few rest on in full is worth more than half of what all of them do: those that came last are set aside, to begin anew later)
        on.goes_on = open.clone();
        let mut left;
        loop {
            let many = on.goes_on.iter().filter(|o| **o).count();
            left = gpu.wave_carry(&on.goes_on, on.share, many <= 2, &on.left);
            if !left.cut || many <= 2 {
                break;
            }
            on.goes_on.iter_mut().filter(|o| **o).take(many.div_ceil(4)).for_each(|o| *o = false);
        }
        on.left = left;
        on.full = on.left.len() as f32 / room.nodes as f32;
        on.sound = true;
        went.carry_ms[1] = t.elapsed().as_secs_f64() * 1e3;
        went.left = on.left.len();
    }
    if !hints.stream.as_ref().is_some_and(|on| on.hold) {
        let t = Instant::now();
        let l = gpu.wave_keep(number);
        went.run(gpu, &l)?;
        went.ms[0] += t.elapsed().as_secs_f64() * 1e3;
        hints.known.clear();
        hints.of = number;
    }
    went.secs = t0.elapsed().as_secs_f64();
    // (WAVE_FOUND=FILE:R:N:TICK : as WAVE_PROVE, for whole waves and the map of the position with that tick)
    if let Ok(v) = std::env::var("WAVE_FOUND") {
        let v: Vec<&str> = v.split(':').collect();
        let (want, most, tick): (u32, usize, i32) = (v[1].parse().unwrap(), v[2].parse().unwrap(), v[3].parse().unwrap());
        let i = all.iter().position(|g| g.s.tick == tick).unwrap();
        let g = &all[i];
        let mut found: Vec<(u32, u32)> = (all.len() as u32..gpu.wave_there()).map(|n| (n, gpu.wave_ticks(n))).filter(|f| (f.1 == want || want == 0) && gpu.wave_state(f.0).world == there[i].0.world && gpu.wave_state(f.0).x == there[i].0.x && gpu.wave_known(f.0, f.1).is_some()).collect();
        found.sort_by_key(|f| f.0.wrapping_mul(0x9E37_79B9));
        eprintln!("found {} on {}", found.len(), g.e.map.name);
        found.truncate(most);
        let (mut out, mut one) = (String::new(), String::new());
        for (n, r) in found {
            g.e.state_json(&gpu.wave_state(n).state(g.e, &g.s), &mut one);
            let b = gpu.wave_bounds(n);
            out += &format!("{{\"state\":{one},\"us\":{},\"game\":\"n{n}\",\"r\":{r},\"lo\":{},\"hi\":{},\"about\":{:?}}}\n", g.x, b[0], b[1], gpu.wave_about(n));
        }
        // (each solve that goes on from the one before has a file of its own)
        std::fs::write(if hints.stream.is_some() { format!("{}.{number}", v[0]) } else { v[0].to_string() }, out).unwrap();
    }
    Ok(((0..all.len() as u32).map(|i| gpu.wave_bounds(i)).collect(), went))
}

/// There is no room to go on: what was known when all still had some holds, and is what comes back.
fn no_room(gpu: &mut LastGpu, mut went: Went, hints: &mut Hints, t0: Instant) -> Went {
    (went.lists, went.turns) = (gpu.wave_held().0, gpu.wave_held().1 as u32);
    eprintln!("no room after {} waves, what was known before stays: {:?}, {} lists of {} turns", went.told.waves, went.told, went.lists, went.turns);
    hints.known.clear();
    hints.of = 0;
    went.waves = went.told.waves;
    went.secs = t0.elapsed().as_secs_f64();
    went
}

/// May the other hit each side with power in a last tick? (By a pad it can come to, by its own step or pushed there.)
fn may_power(g: &Given, st: &State) -> [bool; 2] {
    [1 - g.x, g.x].map(|o| {
        let f = &st.fighters[o];
        f.power_until != victris_engine::state::NO_BUFF || (0..g.e.map.pads.len()).any(|k| g.e.map.pads[k].kind == victris_engine::map::PadKind::Power && (st.pads[k].available || st.pads[k].respawn_tick <= st.tick + 1) && (g.e.map.pads[k].pos[0] - f.pos[0]).abs().max((g.e.map.pads[k].pos[1] - f.pos[1]).abs()) <= 4)
    })
}
