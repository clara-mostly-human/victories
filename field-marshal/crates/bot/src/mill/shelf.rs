//! What the waves found out about positions, kept from one solve to the next, in memory and in a file: by the store's own
//! fingerprint (`Window::key`, which has the ticks to go in it), positions without anything in the air. Each has a floor and a
//! ceiling of its worth, and for each of the two the turns that make sure of it and how likely that plan is on each tile in each
//! tick (`victris_gpu::wave::Plan`): so the floor holds for the position with any shots too, less what they can hit of that.
//!
//! A file: `MAGIC`, then entries in the order they came, each its key (16 bytes), how many bytes follow (2) and those. A later entry
//! of the same key adds to the ones before.

use crate::store::{pack, unpack, SYMS};
use std::collections::HashMap;
use std::io::Write;
use victris_engine::geom::P;
use victris_engine::Engine;
use victris_gpu::wave::{code, turn, Known, Plan};

const MAGIC: &[u8; 8] = b"VSHELF04";

#[derive(Default)]
pub struct Shelf {
    at: HashMap<u128, Box<[u8]>>,
    new: Vec<u128>,
    file: Option<std::path::PathBuf>,
    /// bytes of all entries
    pub size: usize,
}

struct Rd<'a>(&'a [u8], usize);
impl Rd<'_> {
    fn n<const N: usize>(&mut self) -> Option<[u8; N]> {
        let v = self.0.get(self.1..self.1 + N)?.try_into().ok();
        self.1 += N;
        v
    }
    fn b(&mut self) -> Option<u8> {
        self.n::<1>().map(|b| b[0])
    }
}

/// `at`: where our fighter and theirs stand, `pic`: the picture the key was made in. The turns are kept as it shows them.
fn write(e: &Engine, k: &Known, at: [P; 2], pic: usize, d: u8) -> Vec<u8> {
    let mut o = Vec::with_capacity(128);
    o.push(d);
    o.push(k.plans.iter().enumerate().map(|(z, p)| (p.is_some() as u8) << z).sum::<u8>());
    for v in [k.v[0], k.v[1], k.ests[0], k.ests[1]] {
        o.extend(v.to_le_bytes());
    }
    for z in 0..2 {
        // (the mix behind the bound, then with no odds what else was thought of)
        let mix: Vec<(u32, u16)> = k.plans[z].iter().flat_map(|p| p.turns.iter().copied()).collect();
        let rest = k.guess[z].iter().filter(|t| mix.iter().all(|m| m.0 != **t)).take(8).map(|t| (*t, 0));
        let l: Vec<(u32, u16)> = mix.iter().copied().chain(rest).filter_map(|(t, p)| (t >> 5 & 7 != 4).then(|| pack(&turn(e, t), at[z], SYMS[pic])).flatten().map(|t| (t, p))).collect();
        o.push(l.len() as u8);
        for (t, p) in l {
            o.extend(t.to_le_bytes());
            o.extend(p.to_le_bytes());
        }
        if let Some(p) = &k.plans[z] {
            o.push(p.on.len() as u8);
            for (far, on) in &p.on {
                o.extend([*far, on.len() as u8]);
                o.extend(on.iter().flat_map(|c| [c.0, c.1]));
            }
        }
    }
    o
}
fn read(e: &Engine, b: &[u8], at: [P; 2], pic: usize) -> Option<(u8, Known)> {
    let mut r = Rd(b, 0);
    let d = r.b()?;
    let has = r.b()?;
    let mut f = [0.0; 4];
    for v in &mut f {
        *v = f32::from_le_bytes(r.n()?);
    }
    let mut k = Known { v: [f[0], f[1]], ests: [f[2], f[3]], ..Default::default() };
    for z in 0..2 {
        let mut turns = Vec::new();
        for _ in 0..r.b()? {
            let (t, p) = (u32::from_le_bytes(r.n()?), u16::from_le_bytes(r.n()?));
            let t = code(e, &unpack(t, at[z], SYMS[pic]))?;
            k.guess[z].push(t);
            if p > 0 {
                turns.push((t, p));
            }
        }
        if has >> z & 1 == 1 {
            let mut on = Vec::new();
            for _ in 0..r.b()? {
                let (far, n) = (r.b()?, r.b()?);
                let mut l = Vec::with_capacity(n as usize);
                for _ in 0..n {
                    l.push((r.b()?, r.b()?));
                }
                on.push((far, l));
            }
            k.plans[z] = Some(Plan { turns, on });
        }
    }
    Some((d, k))
}
/// The plans' tiles from one picture to another.
pub fn repicture(k: &mut Known, from: usize, to: usize) {
    if from == to {
        return;
    }
    for (_, on) in k.plans.iter_mut().flatten().flat_map(|p| &mut p.on) {
        for c in on.iter_mut().filter(|c| c.0 < 225) {
            let v = SYMS[to].v(SYMS[from].back().v([c.0 as i32 % 15 - 7, c.0 as i32 / 15 - 7]));
            c.0 = ((v[1] + 7) * 15 + v[0] + 7) as u8;
        }
    }
}

impl Shelf {
    /// What the file holds, if it is there; `save` adds to it.
    pub fn open(path: &str) -> std::io::Result<Shelf> {
        let mut s = Shelf { file: Some(path.into()), ..Default::default() };
        let b = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(s),
            Err(e) => return Err(e),
        };
        if b.len() < 8 || &b[..8] != MAGIC {
            return Err(std::io::Error::other("not a shelf"));
        }
        let mut at = 8;
        while at + 18 <= b.len() {
            let key = u128::from_be_bytes(b[at..at + 16].try_into().unwrap());
            let n = u16::from_le_bytes(b[at + 16..at + 18].try_into().unwrap()) as usize;
            // (cut off while it was written)
            let Some(v) = b.get(at + 18..at + 18 + n) else { break };
            s.set(key, v.into());
            at += 18 + n;
        }
        s.new.clear();
        Ok(s)
    }
    fn set(&mut self, key: u128, v: Box<[u8]>) {
        self.size += v.len() + 18;
        if let Some(old) = self.at.insert(key, v) {
            self.size -= old.len() + 18;
        }
    }
    pub fn len(&self) -> usize {
        self.at.len()
    }
    pub fn is_empty(&self) -> bool {
        self.at.is_empty()
    }
    pub fn get(&self, e: &Engine, key: u128, at: [P; 2], pic: usize) -> Option<(u8, Known)> {
        read(e, self.at.get(&key)?, at, pic)
    }
    /// Adds what is known now, `d` ticks deep, to what was (a deeper answer is never written over by a shallower one, nor an answer
    /// by no more than a bound). `done`: how far apart floor and ceiling of an answer are at most. True: it is more.
    pub fn put(&mut self, e: &Engine, key: u128, k: &Known, at: [P; 2], pic: usize, d: u8, done: f32) -> bool {
        let mut k = k.clone();
        let old = self.get(e, key, at, pic);
        if old.as_ref().is_some_and(|(was, o)| *was > d || (*was < d && o.v[1] - o.v[0] <= done && k.v[1] - k.v[0] > done)) {
            return false;
        }
        if let Some((_, old)) = old.filter(|o| o.0 == d) {
            let more = [k.v[0] > old.v[0] + 1e-4 && k.plans[0].is_some(), k.v[1] < old.v[1] - 1e-4 && k.plans[1].is_some()];
            if more == [false; 2] {
                return false;
            }
            for z in 0..2 {
                if !more[z] && old.plans[z].is_some() {
                    k.v[z] = old.v[z];
                    k.plans[z] = old.plans[z].clone();
                }
            }
        }
        let b = write(e, &k, at, pic, d);
        if b.len() > 65535 {
            return false;
        }
        self.set(key, b.into());
        self.new.push(key);
        true
    }
    /// Writes what is new to the file.
    pub fn save(&mut self) -> std::io::Result<()> {
        let Some(path) = &self.file else { return Ok(()) };
        let mut o = Vec::new();
        for k in &self.new {
            let v = &self.at[k];
            o.extend(k.to_be_bytes());
            o.extend((v.len() as u16).to_le_bytes());
            o.extend(&v[..]);
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
        if f.metadata()?.len() == 0 {
            f.write_all(MAGIC)?;
        }
        f.write_all(&o)?;
        self.new.clear();
        Ok(())
    }
}
