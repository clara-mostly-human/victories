//! Whole last ticks on the GPU: for thousands of positions a trip, what each side can guarantee
//! itself over one tick when the other answers knowing its turn (`last.metal`). It is what
//! `marshal::onetick` works out for one position on the CPU, to the point.
//!
//! The caller gives the turns; there may be any number of them, on up to 64 bodies a side (a
//! body: a move or dash, with the repulsor or nothing). A position the port cannot hold comes
//! back as None and is the caller's to work out.

use crate::*;

const SHADER2: &str = concat!(include_str!("step.metal"), include_str!("last.metal"));

#[cfg(target_os = "macos")]
extern "C" {
    fn vlast_open(src: *const c_char, entries: *const c_char, err: *mut c_char, errlen: usize) -> *mut c_void;
    fn vlast_close(g: *mut c_void);
    fn vlast_buf(g: *mut c_void, slot: i32, which: i32, bytes: usize) -> *mut c_void;
    fn vlast_commit(g: *mut c_void, slot: i32, n: *const u32) -> i32;
    fn vlast_wait(g: *mut c_void, slot: i32, gpu_ms: *mut f64) -> i32;
}
#[cfg(not(target_os = "macos"))]
mod none {
    use std::ffi::{c_char, c_void};
    pub unsafe fn vlast_open(_src: *const c_char, _entries: *const c_char, _err: *mut c_char, _errlen: usize) -> *mut c_void {
        std::ptr::null_mut()
    }
    pub unsafe fn vlast_close(_g: *mut c_void) {}
    pub unsafe fn vlast_buf(_g: *mut c_void, _slot: i32, _which: i32, _bytes: usize) -> *mut c_void {
        std::ptr::null_mut()
    }
    pub unsafe fn vlast_commit(_g: *mut c_void, _slot: i32, _n: *const u32) -> i32 {
        -1
    }
    pub unsafe fn vlast_wait(_g: *mut c_void, _slot: i32, _gpu_ms: *mut f64) -> i32 {
        -1
    }
}
#[cfg(not(target_os = "macos"))]
use none::*;

const L_STATES: i32 = 4;
const L_SWEEPS: i32 = 5;
const L_FLIGHTS: i32 = 6;
const L_GAMES: i32 = 7;
const L_BODIES: i32 = 8;
const L_TURNS: i32 = 9;
const L_PAIRS: i32 = 10;
const L_ENDS: i32 = 11;
const L_HITS: i32 = 12;
const L_ANY: i32 = 13;
const L_BOUNDS: i32 = 14;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GGame {
    world_x: u32,
    ends: u32,
    bodies: u32,
    nb: [u32; 2],
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GBody {
    code: u32,
    bare: u16,
    dash: u16,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GTurn {
    game: u32,
    body: u16,
    shot: i16,
    aim: [i16; 2],
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GBounds {
    floor: i32,
    ceiling: i32,
    flags: u32,
    pad: u32,
}
/// bytes of a `GEnd`
const END: usize = 12;

/// One position to work out, seen from seat `x`.
#[derive(Clone, Copy)]
pub struct Game<'a> {
    pub e: &'a Engine,
    pub s: &'a State,
    pub x: usize,
}

/// What the trips so far came to.
#[derive(Clone, Copy, Default, Debug)]
pub struct Trips {
    pub trips: u64,
    pub games: u64,
    pub pairs: u64,
    pub turns: u64,
    /// positions sent back to the CPU
    pub back: u64,
    pub gpu_ms: f64,
    /// this thread's time packing and unpacking, and waiting for the GPU
    pub pack_ms: f64,
    pub wait_ms: f64,
}

/// A queue to the GPU with the tables of the maps and rules it has met. One for each thread.
pub struct LastGpu {
    h: *mut c_void,
    /// by the engine's address: engines must outlive this
    worlds: Vec<(usize, Option<u32>)>,
    rules: Vec<GRules>,
    walls: Vec<u8>,
    blocked: Vec<u8>,
    los: Vec<u8>,
    sweeps: Vec<GSweep>,
    pub trips: Trips,
    // kept between trips
    games: Vec<GGame>,
    bodies: Vec<GBody>,
    turns: Vec<GTurn>,
    list: Vec<RawTurn>,
    held: Vec<bool>,
}

unsafe impl Send for LastGpu {}

impl Drop for LastGpu {
    fn drop(&mut self) {
        unsafe { vlast_close(self.h) }
    }
}

impl LastGpu {
    pub fn open() -> Result<LastGpu, String> {
        let src = CString::new(SHADER2).unwrap();
        let entries = CString::new("last_bodies,last_shots,last_bounds").unwrap();
        let mut err = vec![0u8; 8192];
        let h = unsafe { vlast_open(src.as_ptr(), entries.as_ptr(), err.as_mut_ptr() as *mut c_char, err.len()) };
        if h.is_null() {
            let end = err.iter().position(|b| *b == 0).unwrap_or(err.len());
            return Err(String::from_utf8_lossy(&err[..end]).to_string());
        }
        Ok(LastGpu { h, worlds: Vec::new(), rules: Vec::new(), walls: Vec::new(), blocked: Vec::new(), los: Vec::new(), sweeps: Vec::new(), trips: Trips::default(), games: Vec::new(), bodies: Vec::new(), turns: Vec::new(), list: Vec::new(), held: Vec::new() })
    }

    fn buf<T>(&self, which: i32, n: usize) -> &mut [T] {
        unsafe {
            let p = vlast_buf(self.h, 0, which, n.max(1) * std::mem::size_of::<T>()) as *mut T;
            assert!(!p.is_null(), "GPU buffer");
            std::slice::from_raw_parts_mut(p, n)
        }
    }
    fn send<T: Copy>(&self, which: i32, v: &[T]) {
        self.buf::<T>(which, v.len()).copy_from_slice(v);
    }

    /// The number of this engine's map and rules; None when the port does not hold them.
    fn world(&mut self, e: &Engine) -> Option<u32> {
        let at = e as *const Engine as usize;
        if let Some(k) = self.worlds.iter().find(|k| k.0 == at) {
            return k.1;
        }
        let guns = e.rules.attacks.iter().filter(|a| matches!(a.kind, AttackKind::Projectile { .. })).count();
        // (frost that goes off in the tick it is thrown would be a turn of its own)
        let slow = e.rules.attacks.iter().all(|a| !matches!(a.kind, AttackKind::Area { fuse, .. } if fuse < 1));
        let small = e.map.w < 120 && e.map.h < 120;
        let mut w = None;
        if let (Ok(mut g), true) = (g_rules(e, self.walls.len() as i32, self.los.len() as i32), guns <= 1 && slow && small && self.rules.len() < 127) {
            g.sweep_off = [-1; 4];
            for (i, a) in e.rules.attacks.iter().enumerate() {
                if let AttackKind::Projectile { range, speed, .. } = a.kind {
                    g.sweep_off[i] = self.sweeps.len() as i32;
                    self.sweeps.extend(sweep_table(speed, range.map_or(UNLIMITED_TRAVEL as i32, |r| r * SUB as i32)));
                }
            }
            let (a, b, l) = map_tables(e);
            self.walls.extend(a);
            self.blocked.extend(b);
            self.los.extend(l);
            w = Some(self.rules.len() as u32);
            self.rules.push(g);
            self.send(0, &self.rules);
            self.send(1, &self.walls);
            self.send(2, &self.blocked);
            self.send(3, &self.los);
            self.send(L_SWEEPS, &self.sweeps);
        }
        self.worlds.push((at, w));
        w
    }

    /// Our floor and ceiling in each of `all`, in one trip; None where the CPU must work it
    /// out. `turns` lists a seat's turns.
    pub fn play(&mut self, all: &[Game], turns: &dyn Fn(&Engine, &State, usize, &mut Vec<RawTurn>), out: &mut Vec<Option<(i32, i32)>>) -> Result<(), String> {
        out.clear();
        if all.is_empty() {
            return Ok(());
        }
        let t0 = std::time::Instant::now();
        self.games.clear();
        self.bodies.clear();
        self.turns.clear();
        self.held.clear();
        let states = self.buf::<GState>(L_STATES, all.len()) as *mut [GState];
        let flights = self.buf::<GFlight>(L_FLIGHTS, all.len() * GP) as *mut [GFlight];
        let (states, flights) = unsafe { (&mut *states, &mut *flights) };
        let mut list = std::mem::take(&mut self.list);
        let mut ends = 0usize;
        for (g, q) in all.iter().enumerate() {
            let from = (self.bodies.len(), self.turns.len());
            let mut game = GGame { ends: ends as u32, bodies: from.0 as u32, ..Default::default() };
            let mut fits = false;
            if let Some(w) = self.world(q.e) {
                game.world_x = w | (q.x as u32) << 8;
                fits = pack(q.e, q.s, &mut states[g], &mut flights[g * GP..(g + 1) * GP]);
                for z in 0..2 {
                    if fits {
                        turns(q.e, q.s, if z == 0 { q.x } else { 1 - q.x }, &mut list);
                        match self.side(q.e, g, z, &list) {
                            Some(n) => game.nb[z as usize] = n,
                            None => fits = false,
                        }
                    }
                }
            }
            if !fits {
                self.bodies.truncate(from.0);
                self.turns.truncate(from.1);
                game.nb = [0; 2];
            }
            self.held.push(fits);
            ends += (game.nb[0] * game.nb[1]) as usize;
            self.games.push(game);
        }
        self.list = list;
        self.send(L_GAMES, &self.games);
        self.send(L_BODIES, &self.bodies);
        self.send(L_TURNS, &self.turns);
        let of = self.buf::<u32>(L_PAIRS, ends);
        for (g, q) in self.games.iter().enumerate() {
            of[q.ends as usize..(q.ends + q.nb[0] * q.nb[1]) as usize].fill(g as u32);
        }
        self.buf::<u8>(L_ENDS, ends * END);
        self.buf::<[u32; 2]>(L_HITS, self.turns.len());
        self.buf::<[u32; 2]>(L_ANY, self.bodies.len()).fill([0; 2]);
        self.buf::<GBounds>(L_BOUNDS, all.len()).fill(GBounds { floor: i32::MIN, ceiling: i32::MAX, flags: 0, pad: 0 });
        let n = [ends as u32, self.turns.len() as u32, self.turns.len() as u32];
        let rc = unsafe { vlast_commit(self.h, 0, n.as_ptr()) };
        if rc != 0 {
            return Err(format!("commit failed ({rc})"));
        }
        let t1 = std::time::Instant::now();
        let mut ms = 0.0;
        let rc = unsafe { vlast_wait(self.h, 0, &mut ms) };
        if rc != 0 {
            return Err(format!("GPU batch failed ({rc})"));
        }
        let t2 = std::time::Instant::now();
        let got = self.buf::<GBounds>(L_BOUNDS, all.len());
        for ((q, b), held) in all.iter().zip(got.iter()).zip(&self.held) {
            let here = q.s.fighters[q.x].hp.max(0) - q.s.fighters[1 - q.x].hp.max(0);
            out.push((*held && b.flags == 0).then(|| (b.floor - here, b.ceiling - here)));
        }
        let t = &mut self.trips;
        t.trips += 1;
        t.games += all.len() as u64;
        t.pairs += ends as u64;
        t.turns += self.turns.len() as u64;
        t.back += out.iter().filter(|o| o.is_none()).count() as u64;
        t.gpu_ms += ms;
        t.wait_ms += (t2 - t1).as_secs_f64() * 1e3;
        t.pack_ms += ((t1 - t0) + t2.elapsed()).as_secs_f64() * 1e3;
        Ok(())
    }

    /// Side `z`'s turns cut into bodies and shots; how many bodies, or None when it does not fit.
    fn side(&mut self, e: &Engine, g: usize, z: u32, list: &[RawTurn]) -> Option<u32> {
        let first = self.bodies.len();
        // by move (none, 8 steps, 8 dashes) and with the repulsor or not: its body, 255 none
        let mut of = [[255u8; 2]; 17];
        for t in list {
            let go = match (t.mv, t.dash) {
                (_, DirIn::Dir(d)) => 9 + d as usize,
                (DirIn::Dir(d), _) => 1 + d as usize,
                (DirIn::None, DirIn::None) => 0,
                _ => return None,
            };
            let (burst, shot, aim) = match t.attack {
                AttackIn::None => (0, -1, [0; 2]),
                AttackIn::Named { attack, target } => match (&e.rules.attacks[attack as usize].kind, target) {
                    (AttackKind::Projectile { .. }, TargetIn::Tile(p)) => (0, attack as i16, [p[0] as i16, p[1] as i16]),
                    (AttackKind::Burst { .. }, _) => (1, -1, [0; 2]),
                    // frost thrown now hurts nobody this tick
                    (AttackKind::Area { .. }, _) => continue,
                    _ => return None,
                },
                _ => return None,
            };
            if of[go][burst] == 255 {
                let n = self.bodies.len() - first;
                if n >= 64 || (burst == 1 && of[go][0] == 255) || (shot >= 0) {
                    // (the move alone comes before the same move with an attack on every list)
                    return None;
                }
                of[go][burst] = n as u8;
                self.bodies.push(GBody { code: t.pack()?, bare: of[go][0] as u16, dash: (go > 8) as u16 });
            }
            self.turns.push(GTurn { game: g as u32 | z << 31, body: of[go][burst] as u16, shot, aim });
        }
        Some((self.bodies.len() - first) as u32).filter(|n| *n > 0)
    }
}
