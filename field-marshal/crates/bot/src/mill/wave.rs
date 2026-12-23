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
}

/// What the CPU still does.
pub struct By<'a> {
    /// what a last tick is worth to the seat of position `i`
    /// (and how likely its plan and the other's are on each tile: `one_tick_chances`)
    pub last: &'a dyn Fn(usize, &State) -> (f64, [[u16; 121]; 2]),
    /// a side's turns with so many ticks to go, and a number for the list
    pub turns: &'a dyn Fn(usize, &State, usize, u32) -> Vec<RawTurn>,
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
pub type Hints = HashMap<(usize, u128), (f32, [Vec<u32>; 2])>;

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

fn hint(gpu: &mut LastGpu, lists: &Lists, by: &By, hints: &Hints, g: &Given, i: usize, node: u32, w: u32, s: &State, r: u32) -> bool {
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
    let r = solve_on(&mut gpu, t0, all, depth, eps, most, tries, room, by, hints, shelf);
    if r.is_ok() {
        OPEN.lock().unwrap().push(gpu);
    }
    r
}
#[allow(clippy::too_many_arguments)]
fn solve_on(gpu: &mut LastGpu, t0: Instant, all: &[Given], depth: u32, eps: f32, most: u32, tries: u32, room: Room, by: &By, hints: &mut Hints, mut shelf: Option<&mut Shelf>) -> Result<(Vec<[f32; 2]>, Went), String> {
    gpu.depth = depth;
    gpu.ends = Default::default();
    let mut wins = Windows::default();
    let mut there = Vec::new();
    for g in all {
        let w = world(gpu, &mut wins, g.e, g.win).ok_or("a world the GPU does not hold")?;
        let s = WvState::of(g.e, &g.s, w, g.x).ok_or("a position the GPU does not hold")?;
        there.push((s, g.win.key(&g.s, g.x, depth).0));
    }
    gpu.wave_open(room, &there, depth, eps, tries);
    let mut lists = Lists::default();
    for (i, g) in all.iter().enumerate() {
        lists.put(gpu, by, g, i, i as u32, there[i].0.world as u32, &g.s, depth, room.turns)?;
        hint(gpu, &lists, by, hints, g, i, i as u32, there[i].0.world as u32, &g.s, depth);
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
                    gpu.ends_part(0, &mut l);
                }
                went.run(gpu, &l)?;
                let mut born = Vec::new();
                if there_too {
                    // (some may wait for ways to stand, and there is only so much room at once; what the GPU can not work out is for here)
                    let births = gpu.wave_births(r);
                    let mut back = Vec::new();
                    loop {
                        let (next, b) = gpu.ends_done(births);
                        back.extend(b);
                        let Some(from) = next else { break };
                        let mut l = gpu.wave_places(r);
                        gpu.ends_part(from, &mut l);
                        went.run(gpu, &l)?;
                    }
                    if ends_on == 2 || by.check {
                        born = gpu.wave_born(r);
                        for b in &back {
                            *went.whys.entry(b.1).or_insert(0) += 1;
                        }
                        left_over = back.iter().map(|b| b.0).collect();
                    } else {
                        born = gpu.wave_these(back.iter().map(|b| b.0));
                    }
                } else {
                    born.extend(gpu.wave_born(r));
                }
                for (nth, b) in born.into_iter().enumerate() {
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
                        if there_too && (ends_on == 2 || by.check) && !left_over.contains(&(nth as u32)) {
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
                        // (a pad it can come to, by its own step or pushed there)
                        let power = [1 - g.x, g.x].map(|o| {
                            let f = &st.fighters[o];
                            f.power_until != victris_engine::state::NO_BUFF || (0..g.e.map.pads.len()).any(|k| g.e.map.pads[k].kind == victris_engine::map::PadKind::Power && (st.pads[k].available || st.pads[k].respawn_tick <= st.tick + 1) && (g.e.map.pads[k].pos[0] - f.pos[0]).abs().max((g.e.map.pads[k].pos[1] - f.pos[1]).abs()) <= 4)
                        });
                        gpu.wave_on(b.node, on, power);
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
                        went.hinted += hint(gpu, &lists, by, hints, g, i, b.node, there[i].0.world as u32, &st, r - 1) as u64;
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
            if went.waves % 10 == 0 || idle == 4 {
                eprintln!("{:?}\n{}", all[0].s, gpu.wave_node(0));
                eprintln!("table\n{}", gpu.wave_table(std::env::var("WAVE_ID").map_or(0, |v| v.parse().unwrap())));
            }
        }
        if std::env::var("WAVE_SHOW").is_ok() {
            let v = gpu.wave_bounds(0);
            eprintln!("wave {}: {:?} {:?} {:?} {:?}", went.waves, v, gpu.wave_look(0), gpu.wave_bites(), (1..=depth).rev().map(|r| gpu.wave_layer(r)).collect::<Vec<_>>());
        }
    }
    hints.clear();
    for (w, k, v) in gpu.wave_lasts() {
        for i in (0..all.len()).filter(|i| there[*i].0.world == w) {
            hints.insert((i, k), (v, [Vec::new(), Vec::new()]));
        }
    }
    for (n, (i, s)) in &seen {
        if let Some(p) = gpu.wave_plan(*n) {
            let r = depth - (s.tick - all[*i].s.tick) as u32;
            if let Some(k) = stands(all[*i].e, s, all[*i].x) {
                hints.insert((*i, k), p.clone());
            }
            hints.insert((*i, all[*i].win.key(s, all[*i].x, r).0), p);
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
