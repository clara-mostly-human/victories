//! Steps back over the movement map (`victris_engine::movemap`) on the GPU: for every position with only feet in it, both
//! moving at once, the chance to get into a wanted set without ever being in a forbidden one, so many ticks deep.

use std::ffi::{c_char, c_void, CString};
use victris_engine::movemap::{Mirror, MoveMap, GOS};

const NONE: u32 = u32::MAX;
const NARGS: usize = 14;

#[repr(C)]
#[derive(Clone, Copy)]
struct Run {
    kernel: u32,
    bufs: [u32; NARGS],
    from: [u32; NARGS],
    consts: [u32; 4],
    grid: [u32; 3],
    group: u32,
    by: u32,
    alone: u32,
}

#[cfg(movegpu)]
extern "C" {
    fn mg_open(src: *const c_char, err: *mut c_char, len: usize) -> *mut c_void;
    fn mg_close(p: *mut c_void);
    fn mg_kernel(p: *mut c_void, name: *const c_char, c0: u32, c1: u32, c2: u32, err: *mut c_char, len: usize) -> i32;
    fn mg_buf(p: *mut c_void, which: i32, bytes: usize) -> *mut c_void;
    fn mg_run(p: *mut c_void, runs: *const Run, n: i32, ms: *mut f64, err: *mut c_char, len: usize) -> i32;
}
#[cfg(not(movegpu))]
mod none {
    use super::*;
    pub unsafe fn mg_open(_: *const c_char, _: *mut c_char, _: usize) -> *mut c_void { std::ptr::null_mut() }
    pub unsafe fn mg_close(_: *mut c_void) {}
    pub unsafe fn mg_kernel(_: *mut c_void, _: *const c_char, _: u32, _: u32, _: u32, _: *mut c_char, _: usize) -> i32 { -1 }
    pub unsafe fn mg_buf(_: *mut c_void, _: i32, _: usize) -> *mut c_void { std::ptr::null_mut() }
    pub unsafe fn mg_run(_: *mut c_void, _: *const Run, _: i32, _: *mut f64, _: *mut c_char, _: usize) -> i32 { -1 }
}
#[cfg(not(movegpu))]
use none::*;

const V: [u32; 2] = [0, 1];
const OURS: u32 = 2;
const THEIRS: u32 = 3;
const NEXT: u32 = 4;
const PAIRS: u32 = 5;
const ROWS: u32 = 6;
const HITS: u32 = 7;
const MARKS: u32 = 8;
const PAIRS_OF_WAITS: u32 = 9;
const OPEN: u32 = 10;
const OPENS: u32 = 11;
const GROUPS: u32 = 12;
const OFF: u32 = 13;
const KINDS: usize = 16;
/// A position without a mark.
pub const UNMARKED: i16 = i16::MIN;
/// A mark: the side that has it can have it at `worth` right there (ours: at least that much, theirs: at most).
pub fn mark(ours: bool, worth: f32) -> i16 {
    ((worth * 32766.0).round() as i16) & !1 | !ours as i16
}

/// The pairs of waits that allow the same: `back` for them, `mix` if both sides have a choice.
struct Kind {
    back: u32,
    mix: Option<u32>,
    /// their part of the list of pairs of waits
    first: u32,
    n: u32,
    /// and where their part of the list of open positions begins
    from: u32,
}

pub struct MoveGpu<'a> {
    p: *mut c_void,
    pub m: &'a MoveMap,
    kinds: Vec<Kind>,
    mix_groups: u32,
    homes: usize,
    waits: usize,
    places: usize,
    /// by our place: the home and the mirror that takes it there
    home_of: Vec<(u16, Mirror)>,
    /// which of the two tables is the newest
    at: usize,
}

impl Drop for MoveGpu<'_> {
    fn drop(&mut self) {
        unsafe { mg_close(self.p) }
    }
}

impl<'a> MoveGpu<'a> {
    /// `off`: keep how far apart the two bounds of every mixed worth are (`widths`).
    pub fn open(m: &'a MoveMap, off: bool) -> Result<MoveGpu<'a>, String> {
        let (homes, waits, places) = (m.homes.len(), m.n_waits(), m.tiles.len());
        let head = format!("#define WAITS {waits}u\n#define PLACES {places}u\n#define GOS {GOS}u\n#define HOMES {homes}u\n");
        let file = std::env::var("MOVE_METAL").ok().and_then(|f| std::fs::read_to_string(f).ok());
        let src = CString::new(head + file.as_deref().unwrap_or(include_str!("move.metal"))).unwrap();
        let mut err = [0 as c_char; 4096];
        let p = unsafe { mg_open(src.as_ptr(), err.as_mut_ptr(), err.len()) };
        if p.is_null() {
            return Err(format!("no GPU: {}", text(&err)));
        }
        let kernel = |name: &str, c: [u32; 2]| -> Result<u32, String> {
            let mut err = [0 as c_char; 4096];
            let k = unsafe { mg_kernel(p, CString::new(name).unwrap().as_ptr(), c[0], c[1], off as u32, err.as_mut_ptr(), err.len()) };
            if k < 0 { Err(format!("{name}: {}", text(&err))) } else { Ok(k as u32) }
        };
        // the pairs of waits by what they allow
        let can = |w: usize| { let n = m.parts().next[w]; n[1].is_some() as u32 | (n[2].is_some() as u32) << 1 };
        let mut of: Vec<Vec<u32>> = vec![Vec::new(); KINDS];
        for wa in 0..waits {
            for wb in 0..waits {
                of[(can(wa) * 4 + can(wb)) as usize].push((wa * waits + wb) as u32);
            }
        }
        let (mut kinds, mut list, mut from) = (Vec::new(), Vec::new(), 0);
        for (c, v) in of.iter().enumerate().filter(|x| !x.1.is_empty()).rev() {
            let (ca, cb) = (c as u32 / 4, c as u32 % 4);
            let many = |c: u32| if c == 3 { 17 } else { 9 };
            let mix = if ca > 0 && cb > 0 { Some(kernel(&format!("mix_{}_{}", many(ca), many(cb)), [ca, cb])?) } else { None };
            kinds.push(Kind { back: kernel("back", [ca, cb])?, mix, first: list.len() as u32, n: v.len() as u32, from });
            list.extend(v);
            from += if mix.is_some() { (v.len() * homes * places) as u32 } else { 0 };
        }
        let g = MoveGpu { p, m, kinds, mix_groups: kernel("mix_groups", [0; 2])?, homes, waits, places, home_of: m.tiles.iter().enumerate().map(|(i, _)| { let (h, by) = m.parts().home_of[i]; (m.parts().home_nr[h as usize], by) }).collect(), at: 0 };
        g.buf::<u32>(PAIRS_OF_WAITS, list.len()).copy_from_slice(&list);
        g.buf::<u32>(OPEN, from as usize);
        g.buf::<u32>(OPENS, KINDS);
        g.buf::<[u32; 4]>(GROUPS, KINDS);
        g.buf::<f32>(OFF, if off { from as usize } else { 1 });
        g.tables();
        Ok(g)
    }

    #[allow(clippy::mut_from_ref)]
    fn buf<T>(&self, which: u32, n: usize) -> &mut [T] {
        unsafe { std::slice::from_raw_parts_mut(mg_buf(self.p, which as i32, n * std::mem::size_of::<T>()) as *mut T, n) }
    }

    fn tables(&self) {
        let (m, p) = (self.m, self.m.parts());
        let mirror = |x| m.mirrors.iter().position(|y| *y == x).unwrap();
        let place = |t: u16| p.place[t as usize];
        // where a tile of ours goes: its home, and the mirror that takes it there
        let home = |t: u16| {
            let (home, by) = p.home_of[place(t) as usize];
            (p.home_nr[home as usize] as u32, by)
        };
        let ours = self.buf::<u32>(OURS, self.homes * GOS);
        for (h, a) in m.homes.iter().enumerate() {
            for go in 0..GOS {
                ours[h * GOS + go] = p.solo[place(*a) as usize][go].map_or(NONE, |t| { let (n, by) = home(t); n | (mirror(by) as u32) << 16 });
            }
        }
        let theirs = self.buf::<u16>(THEIRS, m.mirrors.len() * self.places * GOS);
        for (i, by) in m.mirrors.iter().enumerate() {
            for b in 0..self.places {
                for go in 0..GOS {
                    theirs[(i * self.places + b) * GOS + go] = p.solo[b][go].map_or(u16::MAX, |t| place(m.image(t, *by)));
                }
            }
        }
        let next = self.buf::<u8>(NEXT, self.waits * 3);
        for (w, n) in p.next.iter().enumerate() {
            (0..3).for_each(|k| next[w * 3 + k] = n[k].unwrap_or(255));
        }
        let pairs = self.buf::<u32>(PAIRS, self.homes * self.places);
        let (mut rows, mut hits): (Vec<[u32; 2]>, Vec<u32>) = (Vec::new(), Vec::new());
        for (h, a) in m.homes.iter().enumerate() {
            // by their place, then (our go, theirs): where that ends
            let mut by = vec![Vec::new(); self.places];
            for ga in 0..GOS {
                for gb in 0..GOS {
                    for (b, a2, b2) in &p.clashes[(h * GOS + ga) * GOS + gb] {
                        by[place(*b) as usize].push((ga, gb, *a2, *b2));
                    }
                }
            }
            for b in 0..self.places {
                let at = &mut pairs[h * self.places + b];
                if m.tiles[b] == *a {
                    *at = NONE;
                } else if by[b].is_empty() {
                    *at = 0;
                } else {
                    let first = rows.len();
                    *at = (first / GOS) as u32 + 1;
                    rows.resize(first + GOS, [0; 2]);
                    for ga in 0..GOS {
                        rows[first + ga][1] = hits.len() as u32;
                        for (_, gb, a2, b2) in by[b].iter().filter(|x| x.0 == ga) {
                            rows[first + ga][0] |= 1 << gb;
                            let (n, m1) = home(*a2);
                            hits.push(n << 16 | place(m.image(*b2, m1)) as u32);
                        }
                    }
                }
            }
        }
        self.buf::<[u32; 2]>(ROWS, rows.len().max(1))[..rows.len()].copy_from_slice(&rows);
        self.buf::<u32>(HITS, hits.len().max(1))[..hits.len()].copy_from_slice(&hits);
        let n = self.homes * self.waits * self.waits;
        for v in V {
            self.buf::<i16>(v, n * self.places);
        }
    }

    pub fn rows(&self) -> usize {
        self.homes * self.waits * self.waits
    }

    #[inline]
    fn index(&self, h: usize, wa: usize, wb: usize, b: usize) -> usize {
        ((wa * self.waits + wb) * self.homes + h) * self.places + b
    }

    /// Starts anew with these marks (the same at every tick) and worth 0 everywhere else.
    pub fn start(&mut self, marks: impl Fn(u16, u16, usize, usize) -> i16 + Sync) {
        let (marked, v) = (self.buf::<i16>(MARKS, self.rows() * self.places), self.buf::<i16>(V[0], self.rows() * self.places));
        for wa in 0..self.waits {
            for wb in 0..self.waits {
                for (h, a) in self.m.homes.iter().enumerate() {
                    for (i, b) in self.m.tiles.iter().enumerate() {
                        let at = self.index(h, wa, wb, i);
                        marked[at] = if a == b { UNMARKED } else { marks(*a, *b, wa, wb) };
                        v[at] = if marked[at] == UNMARKED { 0 } else { marked[at] & !1 };
                    }
                }
            }
        }
        self.at = 0;
    }

    /// So many ticks further back; how many ms the GPU worked on it.
    pub fn back(&mut self, ticks: usize) -> Result<f64, String> {
        let mut runs = Vec::new();
        for _ in 0..ticks {
            let mut bufs = [NONE; NARGS];
            for b in [OURS, THEIRS, NEXT, PAIRS, ROWS, HITS, MARKS, PAIRS_OF_WAITS, OPEN, OPENS, GROUPS, OFF] {
                bufs[b as usize] = b;
            }
            (bufs[0], bufs[1]) = (V[self.at], V[1 - self.at]);
            let mut alone = 0;
            for (k, x) in self.kinds.iter().enumerate() {
                let mut from = [0; NARGS];
                from[PAIRS_OF_WAITS as usize] = x.first * 4;
                runs.push(Run { kernel: x.back, bufs, from, consts: [k as u32, x.from, 0, 0], grid: [self.places as u32, x.n * self.homes as u32, 1], group: 64, by: NONE, alone });
                alone = 1;
            }
            runs.push(Run { kernel: self.mix_groups, bufs, from: [0; NARGS], consts: [0; 4], grid: [KINDS as u32, 1, 1], group: KINDS as u32, by: NONE, alone: 0 });
            alone = 0;
            for (k, x) in self.kinds.iter().enumerate() {
                let Some(kernel) = x.mix else { continue };
                let mut from = [0; NARGS];
                from[PAIRS_OF_WAITS as usize] = x.first * 4;
                runs.push(Run { kernel, bufs, from, consts: [k as u32, x.from, 0, 0], grid: [16 * k as u32, 0, 0], group: 32, by: GROUPS, alone });
                alone = 1;
            }
            self.at = 1 - self.at;
        }
        let (mut ms, mut err) = (0.0, [0 as c_char; 4096]);
        let ok = unsafe { mg_run(self.p, runs.as_ptr(), runs.len() as i32, &mut ms, err.as_mut_ptr(), err.len()) };
        if ok != 0 { Err(text(&err)) } else { Ok(ms) }
    }

    /// What every position is worth (32766: 1), by our wait, their wait, our home and their place.
    pub fn values(&self) -> &[i16] {
        self.buf(V[self.at], self.rows() * self.places)
    }

    /// How many positions both sides had to mix in, in the last tick; how far apart the two bounds were on average, and at most.
    pub fn mixed(&self, off: bool) -> (u64, f64, f64) {
        let (n, all) = (self.buf::<[u32; 4]>(GROUPS, KINDS), self.kinds.last().map_or(0, |k| k.from + k.n * (self.homes * self.places) as u32) as usize);
        let w = if off { &*self.buf::<f32>(OFF, all) } else { &[] };
        let (mut many, mut sum, mut most) = (0, 0.0, 0f64);
        for (k, x) in self.kinds.iter().enumerate() {
            many += n[k][3] as u64;
            if off && x.mix.is_some() {
                for w in &w[x.from as usize..(x.from + n[k][3]) as usize] {
                    (sum, most) = (sum + *w as f64, most.max(*w as f64));
                }
            }
        }
        (many, sum / many.max(1) as f64 / 32766.0, most / 32766.0)
    }

    /// Where a position is in `values`, seen from any of our tiles.
    pub fn place(&self, a: u16, b: u16, wa: usize, wb: usize) -> usize {
        let place = |t: u16| self.m.tiles.binary_search(&t).unwrap();
        let (h, by) = self.home_of[place(a)];
        self.index(h as usize, wa, wb, place(self.m.image(b, by)))
    }
}

fn text(err: &[c_char]) -> String {
    err.iter().take_while(|c| **c != 0).map(|c| *c as u8 as char).collect()
}
