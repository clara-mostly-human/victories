//! Steps back over the movement map (`victris_engine::movemap`) on the GPU: for every position with only feet in it, both
//! moving at once, the chance to get into a wanted set without ever being in a forbidden one, so many ticks deep.

use std::ffi::{c_char, c_void, CString};
use victris_engine::geom::{add, DIR_VEC};
use victris_engine::movemap::{Mirror, MoveMap, GOS};
use victris_engine::setuppack::{query, Pack};

const NONE: u32 = u32::MAX;
const NARGS: usize = 20;

#[repr(C)]
#[derive(Clone, Copy)]
struct Run {
    kernel: u32,
    bufs: [u32; NARGS],
    from: [u32; NARGS],
    consts: [u32; 12],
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
/// The worth of every position with every weapon ready, very many ticks deep, by who has a power-up (1: we, 2: they).
const FAR: [u32; 4] = [20, 21, 22, 23];
const LISTS: u32 = 9;
const OPEN: u32 = 10;
const OPENS: u32 = 11;
const GROUPS: u32 = 12;
const OFF: u32 = 13;
const STARTS: u32 = 14;
const NEEDS: u32 = 15;
const NETS: u32 = 16;
const HOTS: u32 = 17;
const MANY: u32 = 18;
const FEET: u32 = 19;
/// How many setups there may be.
const SETUPS: usize = 1 << 21;
const KINDS: usize = 16;
const MOST_TICKS: usize = 128;
/// The longest wait there is for a weapon.
const LONG: i32 = 14;
/// What 1 hp is in the tables.
pub const HP: f32 = 250.0;

/// The pairs of waits that allow the same: `back` for them, `mix` if both sides have a choice.
struct Kind {
    back: u32,
    mix: Option<u32>,
    waits: Vec<u32>,
    /// where their part of the list of open positions begins
    from: u32,
}

/// What a search looks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Form {
    /// only we go for setups; the other side only sees to it that we don't get there
    pub alone: bool,
    /// what a tick more on the way leaves of a worth
    pub fade: f32,
    /// 1 hp in the tables
    pub hp: f32,
    /// tables of floats (`fine`) in place of 16 bits (`values`), only for `far_part`
    pub fine: bool,
}
impl Default for Form {
    fn default() -> Form {
        Form { alone: false, fade: 1.0, hp: HP, fine: false }
    }
}

/// What a fighter has beside its feet: in how many ticks gun, push and frost are ready, and for how many ticks its
/// power-up still runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Arms {
    pub waits: [i32; 3],
    pub power: i32,
}
impl Arms {
    pub fn after(&self, ticks: i32) -> Arms {
        Arms { waits: self.waits.map(|w| (w - ticks).max(0)), power: (self.power - ticks).max(0) }
    }
    /// In how many ticks nothing of it changes any more. A power-up that lasts longer than `LONG` is taken to last.
    fn settles(&self) -> i32 {
        self.waits.iter().copied().max().unwrap().max(if self.power <= LONG { self.power } else { 0 })
    }
}

/// Where a search begins: both tiles, both waits (places in `MoveMap::waits`), what each has beside; ours first.
#[derive(Clone, Copy, Debug)]
pub struct Now {
    pub tiles: [u16; 2],
    pub waits: [usize; 2],
    pub arms: [Arms; 2],
}

/// Which positions one tick needs: by mirror the homes and places, and the pairs of waits.
struct Need {
    parts: Vec<(Vec<u32>, Vec<u32>)>,
    waits: Vec<bool>,
}

pub struct MoveGpu<'a> {
    p: *mut c_void,
    pub form: Form,
    pub m: &'a MoveMap,
    kinds: Vec<Kind>,
    mix_groups: u32,
    ends: u32,
    hot: u32,
    homes: usize,
    waits: usize,
    places: usize,
    /// by our place: the home and the mirror that takes it there
    home_of: Vec<(u16, Mirror)>,
    /// by tile and go: the tiles it may end on, whoever stands in the way
    paths: Vec<[Vec<u16>; GOS]>,
    /// which of the two tables is the newest
    at: usize,
    /// how deep `FAR` is
    pub far: usize,
    /// how many positions the last run went over, and in how many ticks
    pub went: (u64, usize),
}

impl Drop for MoveGpu<'_> {
    fn drop(&mut self) {
        unsafe { mg_close(self.p) }
    }
}

impl<'a> MoveGpu<'a> {
    /// `off`: keep how far apart the two bounds of every mixed worth are (`mixed`).
    pub fn open(m: &'a MoveMap, off: bool) -> Result<MoveGpu<'a>, String> {
        MoveGpu::open_as(m, off, Form::default())
    }
    pub fn open_as(m: &'a MoveMap, off: bool, form: Form) -> Result<MoveGpu<'a>, String> {
        let (homes, waits, places) = (m.homes.len(), m.n_waits(), m.tiles.len());
        let head = format!("#define WAITS {waits}u\n#define PLACES {places}u\n#define GOS {GOS}u\n#define HOMES {homes}u\n#define SETUPS {SETUPS}u\n#define FADE {:?}f\n{}", form.fade, if form.fine { "#define FINE\n" } else { "" });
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
        let parts = m.parts();
        // the pairs of waits by what they allow
        let can = |w: usize| { let n = parts.next[w]; n[1].is_some() as u32 | (n[2].is_some() as u32) << 1 };
        let mut of: Vec<Vec<u32>> = vec![Vec::new(); KINDS];
        for wa in 0..waits {
            for wb in 0..waits {
                of[(can(wa) * 4 + can(wb)) as usize].push((wa * waits + wb) as u32);
            }
        }
        let (mut kinds, mut from) = (Vec::new(), 0);
        for (c, v) in of.into_iter().enumerate().filter(|x| !x.1.is_empty()).rev() {
            let (ca, cb) = (c as u32 / 4, c as u32 % 4);
            let many = |c: u32| if c == 3 { 17 } else { 9 };
            let mix = if ca > 0 && cb > 0 { Some(kernel(&format!("mix_{}_{}", many(ca), many(cb)), [ca, cb])?) } else { None };
            let n = v.len();
            kinds.push(Kind { back: kernel("back", [ca, cb])?, mix, waits: v, from });
            from += if mix.is_some() { (n * homes * places) as u32 } else { 0 };
        }
        let paths = (0..m.tiles.len()).map(|i| std::array::from_fn(|go| {
            let from = m.tiles[i];
            let Some(to) = parts.solo[i][go] else { return Vec::new() };
            let mut out = vec![from];
            let mut p = m.tile(from);
            while p != m.tile(to) {
                p = add(p, DIR_VEC[(go - 1) % 8]);
                out.push(m.tile_at(p));
            }
            out
        })).collect();
        let home_of = parts.home_of.iter().map(|(h, by)| (parts.home_nr[*h as usize], *by)).collect();
        let g = MoveGpu { p, form, m, kinds, mix_groups: kernel("mix_groups", [0; 2])?, ends: kernel("ends", [0; 2])?, hot: kernel("hot", [0; 2])?, homes, waits, places, home_of, paths, at: 0, far: 0, went: (0, 0) };
        for v in V.into_iter().chain(FAR) {
            if !form.fine {
                g.buf::<i16>(v, g.rows() * places);
            } else if V.contains(&v) {
                g.buf::<f32>(v, g.rows() * places);
            }
        }
        g.buf::<u32>(OPEN, from as usize);
        g.buf::<u32>(OPENS, KINDS);
        g.buf::<[u32; 4]>(GROUPS, KINDS);
        g.buf::<f32>(OFF, if off { from as usize } else { 1 });
        g.buf::<u32>(LISTS, MOST_TICKS * (waits * waits + m.mirrors.len() * (homes + places)));
        for (w, x) in g.buf::<[u32; 2]>(FEET, waits * waits).iter_mut().enumerate() {
            // (the feet's fields of what `asks` gives, which the weapons don't change)
            *x = g.asks([Arms::default(); 2], w / waits, w % waits).map(|q| (q & 0xfff | (q >> 24 & 0xfff) << 12) as u32);
        }
        g.buf::<[u16; 2]>(MANY, homes * places);
        g.buf::<[u32; 4]>(STARTS, homes * places);
        g.buf::<u64>(NEEDS, 1);
        g.buf::<i16>(NETS, 1);
        g.tables();
        Ok(g)
    }

    #[allow(clippy::mut_from_ref)]
    fn buf<'b, T>(&self, which: u32, n: usize) -> &'b mut [T] {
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
    }

    pub fn rows(&self) -> usize {
        self.homes * self.waits * self.waits
    }
    #[inline]
    fn index(&self, h: usize, wa: usize, wb: usize, b: usize) -> usize {
        ((wa * self.waits + wb) * self.homes + h) * self.places + b
    }

    /// The setups both sides go for. (`settle` has to run again after it.)
    pub fn setups(&mut self, p: &Pack) {
        let m = self.m;
        assert!(p.len() <= SETUPS);
        self.buf::<[u32; 2]>(HOTS, 2 * SETUPS);
        self.buf::<u64>(NEEDS, p.len().max(1))[..p.len()].copy_from_slice(p.asks_for());
        self.buf::<i16>(NETS, p.len().max(1)).iter_mut().zip(p.wins()).for_each(|(n, w)| *n = (w.net * self.form.hp).round().clamp(0.0, 32767.0) as i16);
        let starts = self.buf::<[u32; 4]>(STARTS, self.homes * self.places);
        for (h, a) in m.homes.iter().enumerate() {
            for (i, b) in m.tiles.iter().enumerate() {
                let (x, y) = (p.lies(*a as usize, *b as usize), if self.form.alone { (0, 0) } else { p.lies(*b as usize, *a as usize) });
                starts[h * self.places + i] = if a == b { [0; 4] } else { [x.0 as u32, x.1 as u32, y.0 as u32, y.1 as u32] };
            }
        }
        self.far = 0;
    }

    /// What a position asks the setups with, by the pair of waits: for ours and for theirs.
    pub fn asks(&self, arms: [Arms; 2], wa: usize, wb: usize) -> [u64; 2] {
        let side = |w: usize, a: &Arms| {
            let (x, c) = (self.m.waits[w], |v: i32| v.clamp(0, 254) as u8);
            ([c(x.held), c(x.step), c(x.dash), c(a.waits[0]), c(a.waits[1]), c(a.waits[2])], a.power)
        };
        let (a, b) = (side(wa, &arms[0]), side(wb, &arms[1]));
        [query(&a, &b), query(&b, &a)]
    }

    fn all(&self) -> Need {
        Need { parts: vec![((0..self.homes as u32).collect(), (0..self.places as u32).collect())], waits: vec![true; self.waits * self.waits] }
    }

    /// Where a fighter can be after 0, 1, ... ticks, and with which waits, whatever the other does (a few more than that).
    fn reach(&self, tile: u16, wait: usize, ticks: usize) -> Vec<(Vec<u16>, Vec<bool>)> {
        let next = self.m.parts().next;
        let place = |t: u16| self.m.tiles.binary_search(&t).unwrap();
        let mut is = vec![vec![false; self.places]; self.waits];
        is[wait][place(tile)] = true;
        let mut out = Vec::new();
        for j in 0..=ticks {
            out.push(((0..self.places).filter(|i| is.iter().any(|w| w[*i])).map(|i| self.m.tiles[i]).collect(), is.iter().map(|w| w.contains(&true)).collect()));
            if j == ticks {
                break;
            }
            let mut then = vec![vec![false; self.places]; self.waits];
            for w in 0..self.waits {
                for i in (0..self.places).filter(|i| is[w][*i]) {
                    for go in 0..GOS {
                        let Some(w2) = next[w][if go == 0 { 0 } else if go < 9 { 1 } else { 2 }] else { continue };
                        self.paths[i][go].iter().for_each(|t| then[w2 as usize][place(*t)] = true);
                    }
                }
            }
            is = then;
        }
        out
    }

    /// What each tick from 0 on needs of the positions that can come up from `now`.
    fn needs(&self, now: &Now, ticks: usize) -> Vec<Need> {
        let (a, b) = (self.reach(now.tiles[0], now.waits[0], ticks), self.reach(now.tiles[1], now.waits[1], ticks));
        let place = |t: u16| self.m.tiles.binary_search(&t).unwrap();
        a.iter().zip(&b).map(|(a, b)| Need {
            parts: self.m.mirrors.iter().filter_map(|by| {
                let homes: Vec<u32> = a.0.iter().map(|t| self.home_of[place(*t)]).filter(|h| h.1 == *by).map(|h| h.0 as u32).collect();
                let mut places: Vec<u32> = b.0.iter().map(|t| place(self.m.image(*t, *by)) as u32).collect();
                places.sort_unstable();
                if homes.is_empty() { None } else { Some((homes, places)) }
            }).collect(),
            waits: (0..self.waits * self.waits).map(|w| a.1[w / self.waits] && b.1[w % self.waits]).collect(),
        }).collect()
    }

    /// From the tick `then` is of (None: the far end) back through the ticks of `arms`, the last one first; `needs`: which
    /// positions of each. How many ms the GPU worked on it.
    fn run(&mut self, then: Option<u32>, arms: &[[Arms; 2]], needs: &[Need]) -> Result<f64, String> {
        assert!(arms.len() == needs.len() && arms.len() <= MOST_TICKS);
        let ww = self.waits * self.waits;
        let lists = self.buf::<u32>(LISTS, MOST_TICKS * (ww + self.m.mirrors.len() * (self.homes + self.places)));
        self.went = (0, arms.len());
        let (mut runs, mut at, mut then) = (Vec::new(), 0, then);
        let mut put = |v: &[u32]| {
            lists[at..at + v.len()].copy_from_slice(v);
            at += v.len();
            (at - v.len()) as u32
        };
        let bufs_of = |then: u32, now: u32| {
            let mut bufs: [u32; NARGS] = std::array::from_fn(|b| b as u32);
            (bufs[0], bufs[1], bufs[8]) = (then, now, NONE);
            bufs
        };
        for (j, need) in needs.iter().enumerate().rev() {
            // (without the feet's fields: at 0 they fit everything)
            let [ours, theirs] = self.asks(arms[j], 0, 0).map(|q| q & !(0xfff | 0xfff << 24));
            let with = [ours as u32, (ours >> 32) as u32, theirs as u32, (theirs >> 32) as u32];
            let consts_of = |c: [u32; 6]| -> [u32; 12] { std::array::from_fn(|i| if i < 6 { c[i] } else if i < 8 { 0 } else { with[i - 8] }) };
            let to = V[1 - self.at];
            let bufs = bufs_of(then.unwrap_or(V[self.at]), to);
            let parts: Vec<_> = need.parts.iter().map(|(h, b)| (put(h), h.len() as u32, put(b), b.len() as u32)).collect();
            if j + 1 == arms.len() || arms[j] != arms[j + 1] {
                runs.push(Run { kernel: self.hot, bufs, from: [0; NARGS], consts: consts_of([0; 6]), grid: [(self.homes * self.places) as u32, 1, 1], group: 32, by: NONE, alone: 0 });
            }
            let mut alone = 0;
            let mut mixes = Vec::new();
            for (k, x) in self.kinds.iter().enumerate() {
                let w: Vec<u32> = x.waits.iter().copied().filter(|w| need.waits[*w as usize]).collect();
                if w.is_empty() {
                    continue;
                }
                let waits = put(&w);
                for (homes, n_homes, places, n_places) in &parts {
                    let consts = consts_of([k as u32, x.from, waits, *homes, *n_homes, *places]);
                    self.went.0 += *n_places as u64 * *n_homes as u64 * w.len() as u64;
                    let kernel = if then.is_some() { x.back } else { self.ends };
                    runs.push(Run { kernel, bufs, from: [0; NARGS], consts, grid: [*n_places, w.len() as u32 * n_homes, 1], group: 64, by: NONE, alone });
                    alone = 1;
                }
                if let (Some(kernel), Some(_)) = (x.mix, then) {
                    mixes.push(Run { kernel, bufs, from: [0; NARGS], consts: consts_of([k as u32, x.from, 0, 0, 0, 0]), grid: [16 * k as u32, 0, 0], group: 32, by: GROUPS, alone: !mixes.is_empty() as u32 });
                }
            }
            if !mixes.is_empty() {
                runs.push(Run { kernel: self.mix_groups, bufs, from: [0; NARGS], consts: [0; 12], grid: [KINDS as u32, 1, 1], group: KINDS as u32, by: NONE, alone: 0 });
                runs.extend(mixes);
            }
            self.at = 1 - self.at;
            then = Some(to);
        }
        let (mut ms, mut err) = (0.0, [0 as c_char; 4096]);
        let ok = unsafe { mg_run(self.p, runs.as_ptr(), runs.len() as i32, &mut ms, err.as_mut_ptr(), err.len()) };
        if ok != 0 { Err(text(&err)) } else { Ok(ms) }
    }

    /// Works out the far part, the same for every search: every weapon ready, `ticks` deep, for each of the four `powers`.
    pub fn settle(&mut self, ticks: usize) -> Result<f64, String> {
        assert!(!self.form.fine);
        let mut ms = 0.0;
        for power in 0..4 {
            ms += self.far_part(power, ticks)?;
            self.buf::<i16>(FAR[power], self.rows() * self.places).copy_from_slice(self.values());
        }
        self.far = ticks;
        Ok(ms)
    }
    /// One of the four, left in `values`.
    pub fn far_part(&mut self, power: usize, ticks: usize) -> Result<f64, String> {
        let arms = [1, 2].map(|z| Arms { waits: [0; 3], power: if power & z != 0 { 15 } else { 0 } });
        let (mut ms, mut done) = (0.0, 0);
        while done < ticks + 1 {
            let n = (ticks + 1 - done).min(16);
            let needs: Vec<Need> = (0..n).map(|_| self.all()).collect();
            ms += self.run((done > 0).then_some(V[self.at]), &vec![arms; n], &needs)?;
            done += n;
        }
        Ok(ms)
    }

    /// The far part as bytes, and from bytes (for the same map and setups).
    pub fn far_bytes(&self) -> Vec<u8> {
        FAR.iter().flat_map(|f| self.buf::<u8>(*f, 2 * self.rows() * self.places).to_vec()).collect()
    }
    pub fn read_far(&mut self, bytes: &[u8], ticks: usize) -> Result<(), String> {
        let n = 2 * self.rows() * self.places;
        if bytes.len() != 4 * n {
            return Err(format!("{} bytes for the far part, not {}", bytes.len(), 4 * n));
        }
        FAR.iter().zip(bytes.chunks(n)).for_each(|(f, b)| self.buf::<u8>(*f, n).copy_from_slice(b));
        self.far = ticks;
        Ok(())
    }

    /// The worth of every position that can come up from `now` in `to` ticks (`values`), looking at least `ticks` ticks deep:
    /// with `settle` done, by as many more as that is deep. `whole`: of all positions, and without the far part.
    pub fn search(&mut self, now: &Now, ticks: usize, to: usize, whole: bool) -> Result<f64, String> {
        let settled = now.arms.iter().map(|a| a.settles()).max().unwrap() as usize;
        let far = !whole && self.far > 0 && settled <= ticks;
        // (the far part is of the tick in which everything is ready)
        let last = if far { settled.max(to + 1) - 1 } else { ticks };
        let arms: Vec<[Arms; 2]> = (to..=last).map(|j| now.arms.map(|a| a.after(j as i32))).collect();
        let needs: Vec<Need> = if whole { arms.iter().map(|_| self.all()).collect() } else { self.needs(now, last).drain(to..).collect() };
        let power = (0..2).map(|z| ((now.arms[z].power > settled as i32) as usize) << z).sum::<usize>();
        self.run(far.then_some(FAR[power]), &arms, &needs)
    }

    /// The whole search for one board: `ticks` is how far to look at least while weapons are not ready yet (14 are enough
    /// after `settle`), then on through the far part.
    pub fn turn(&mut self, now: &Now, ticks: usize) -> Result<Turn, String> {
        self.search(now, ticks, 1, false)?;
        let ([a, b], [wa, wb]) = (now.tiles, now.waits);
        let goes = [(a, wa), (b, wb)].map(|(t, w)| (0..GOS).filter(|g| self.m.may(t, w, *g).is_some()).collect::<Vec<_>>());
        let v = self.values();
        let worth: Vec<Vec<f64>> = goes[0].iter().map(|ga| goes[1].iter().map(|gb| {
            let (a2, b2) = self.m.after(a, b, *ga, *gb);
            v[self.place(a2, b2, self.m.may(a, wa, *ga).unwrap(), self.m.may(b, wb, *gb).unwrap())] as f64 / self.form.hp as f64
        }).collect()).collect();
        let (value, x, y) = solve(&worth);
        Ok(Turn { goes, worth, mix: [x, y], value })
    }

    /// What every position is worth to us (in 1/`HP` hp), by our wait, their wait, our home and their place; `older`: a
    /// tick later.
    pub fn values(&self) -> &[i16] {
        self.buf(V[self.at], self.rows() * self.places)
    }
    pub fn fine(&self) -> &[f32] {
        assert!(self.form.fine);
        self.buf(V[self.at], self.rows() * self.places)
    }
    pub fn older_fine(&self) -> &[f32] {
        assert!(self.form.fine);
        self.buf(V[1 - self.at], self.rows() * self.places)
    }
    pub fn older(&self) -> &[i16] {
        self.buf(V[1 - self.at], self.rows() * self.places)
    }

    /// How many positions both sides had to mix in, in the last tick; how far apart the two bounds were on average, and at
    /// most, in hp.
    pub fn mixed(&self, off: bool) -> (u64, f64, f64) {
        let n = self.buf::<[u32; 4]>(GROUPS, KINDS);
        let (mut many, mut sum, mut most) = (0, 0.0, 0f64);
        for (k, x) in self.kinds.iter().enumerate().filter(|x| x.1.mix.is_some()) {
            many += n[k][3] as u64;
            if off {
                let w = &self.buf::<f32>(OFF, (x.from + n[k][3]) as usize)[x.from as usize..];
                w.iter().for_each(|w| (sum, most) = (sum + *w as f64, most.max(*w as f64)));
            }
        }
        (many, sum / many.max(1) as f64 / self.form.hp as f64, most / self.form.hp as f64)
    }

    /// Where a position is in `values`, seen from any of our tiles.
    pub fn place(&self, a: u16, b: u16, wa: usize, wb: usize) -> usize {
        let place = |t: u16| self.m.tiles.binary_search(&t).unwrap();
        let (h, by) = self.home_of[place(a)];
        self.index(h as usize, wa, wb, place(self.m.image(b, by)))
    }
}

/// The first turn of a search.
#[derive(Clone, Debug)]
pub struct Turn {
    /// our goes and theirs (0 stands still, 1 to 8 step, 9 to 16 dash, as `MoveMap::GOS`)
    pub goes: [Vec<usize>; 2],
    /// by our go and theirs, the worth in hp of the position after them, the setups of later ticks in it
    pub worth: Vec<Vec<f64>>,
    /// how often each side should make each of its goes, and what that is worth to us
    pub mix: [Vec<f64>; 2],
    pub value: f64,
}

/// What a game is worth to the side of the rows with both mixing, and the two mixes (the simplex).
pub fn solve(a: &[Vec<f64>]) -> (f64, Vec<f64>, Vec<f64>) {
    let (m, n) = (a.len(), a[0].len());
    let low = a.iter().flatten().fold(f64::MAX, |x, y| x.min(*y)) - 10.0;
    let mut t: Vec<Vec<f64>> = a.iter().enumerate().map(|(i, r)| r.iter().map(|v| (v - low) / 10.0).chain([1.0 + 1e-10 * (i as f64 * 0.618).fract()]).collect()).collect();
    t.push((0..=n).map(|j| if j < n { -1.0 } else { 0.0 }).collect());
    // (who is in the mix: below n a column, from n on a row)
    let (mut rows, mut cols): (Vec<usize>, Vec<usize>) = ((n..n + m).collect(), (0..n).collect());
    for _ in 0..1000 {
        let Some(q) = (0..n).filter(|j| t[m][*j] < -1e-12).min_by(|x, y| t[m][*x].total_cmp(&t[m][*y])) else { break };
        let p = (0..m).filter(|i| t[*i][q] > 1e-12).min_by(|x, y| (t[*x][n] / t[*x][q]).total_cmp(&(t[*y][n] / t[*y][q]))).unwrap();
        let inv = 1.0 / t[p][q];
        t[p].iter_mut().for_each(|x| *x *= inv);
        let own = t[p].clone();
        for i in (0..=m).filter(|i| *i != p) {
            let f = t[i][q];
            t[i].iter_mut().zip(&own).for_each(|(x, y)| *x -= f * y);
            t[i][q] = -f * inv;
        }
        t[p][q] = inv;
        std::mem::swap(&mut rows[p], &mut cols[q]);
    }
    let sum = t[m][n];
    let (mut x, mut y) = (vec![0.0; m], vec![0.0; n]);
    rows.iter().enumerate().filter(|r| *r.1 < n).for_each(|(i, j)| y[*j] = t[i][n].max(0.0) / sum);
    cols.iter().enumerate().filter(|c| *c.1 >= n).for_each(|(j, i)| x[*i - n] = t[m][j].max(0.0) / sum);
    (10.0 / sum + low, x, y)
}

fn text(err: &[c_char]) -> String {
    err.iter().take_while(|c| **c != 0).map(|c| *c as u8 as char).collect()
}
