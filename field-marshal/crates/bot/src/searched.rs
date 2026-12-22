//! What the learned search made of a position is kept, to start from when the position comes up
//! again (Mike, Dec 22): its value, how the lines were shared out over the turns of both, how many
//! lines that was and which network judged. In a file of its own, never among the exact answers.
//!
//! A position is the same here when all of it is (the tick too), up to the map's mirror images and
//! the two fighters changing places. Only what the very network now playing has found counts.

use crate::session::turn_json;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, RwLock};
use victris_engine::pvnet::Sym;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{same_position, Start};
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, State};

/// Turns with a smaller share of the lines are not kept.
const LEAST: f32 = 0.01;
/// Bits of the first test, whether a position can be among those kept.
const BITS: usize = 1 << 22;

pub struct Searched {
    e: &'static Engine,
    sym: Sym,
    net: String,
    path: String,
    file: Mutex<Option<std::fs::File>>,
    kept: RwLock<HashMap<u64, Start>>,
    may: Vec<AtomicU64>,
}

/// The position with the fighters in each other's place.
fn changed(s: &State) -> State {
    let mut t = *s;
    t.fighters.swap(0, 1);
    for p in t.projectiles.iter_mut().take(s.n_projectiles as usize) {
        p.owner = 1 - p.owner;
    }
    for a in t.areas.iter_mut().take(s.n_areas as usize) {
        a.owner = 1 - a.owner;
    }
    t
}

/// A number every image of the position has, made of a few things that are quick to read.
fn quick(s: &State) -> u64 {
    let f = |i: usize| {
        let f = &s.fighters[i];
        [f.hp, f.cd_move, f.cd_dash, f.cd_attack[0], f.cd_attack[1], f.cd_attack[2], f.damage_dealt].iter().fold(0x51_7C_C1B7u64, |k, v| (k.rotate_left(9) ^ *v as u32 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
    };
    let d = [s.fighters[0].pos[0] - s.fighters[1].pos[0], s.fighters[0].pos[1] - s.fighters[1].pos[1]];
    let k = f(0).wrapping_add(f(1)) ^ ((s.tick as u64) << 32 | (d[0].abs() as u64) << 16 | (d[1].abs() as u64) << 8 | (s.n_projectiles as u64) << 4 | s.n_areas as u64);
    k.wrapping_mul(0xC2B2_AE3D_27D4_EB4F) >> 20
}

impl Searched {
    pub fn open(e: &'static Engine, path: &str, net: &str) -> Searched {
        let s = Searched { e, sym: Sym::of(e), net: net.into(), path: path.into(), file: Mutex::new(None), kept: Default::default(), may: (0..BITS / 64).map(|_| AtomicU64::new(0)).collect() };
        if let Ok(f) = std::fs::File::open(path) {
            for l in std::io::BufReader::new(f).lines().map_while(Result::ok) {
                let Ok(v) = serde_json::from_str::<Value>(&l) else { continue };
                if v["map"] != json!(e.map.name) || v["net"] != json!(s.net) {
                    continue;
                }
                let side = |x: usize| -> Vec<(RawTurn, f32, f32)> { v["turns"][x].as_array().map(|l| l.iter().filter_map(|m| Some((RawTurn::from_json(m.get(0), &e.rules), m.get(1)?.as_f64()? as f32, m.get(2)?.as_f64()? as f32))).collect()).unwrap_or_default() };
                let (Some(key), Some(quick), Some(lines), Some(value)) = (v["key"].as_str().and_then(|k| u64::from_str_radix(k, 16).ok()), v["quick"].as_u64(), v["lines"].as_u64(), v["value"].as_f64()) else { continue };
                s.hold(key, quick, Start { lines: lines as u32, value: value as f32, turns: [side(0), side(1)] });
            }
        }
        s
    }

    fn hold(&self, key: u64, quick: u64, n: Start) -> bool {
        let at = quick as usize % BITS;
        self.may[at / 64].fetch_or(1 << (at % 64), Relaxed);
        let mut l = self.kept.write().unwrap_or_else(|p| p.into_inner());
        if l.get(&key).is_some_and(|o| o.lines >= n.lines) {
            return false;
        }
        l.insert(key, n);
        true
    }

    pub fn len(&self) -> usize {
        self.kept.read().unwrap_or_else(|p| p.into_inner()).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The position's number, the image that has it and whether the fighters change places in it.
    fn name(&self, s: &State) -> (u64, usize, bool) {
        let mut best = (u64::MAX, 0, false);
        for (t, swap) in [(*s, false), (changed(s), true)] {
            for k in (0..4).filter(|k| self.sym.ok[*k]) {
                best = best.min((same_position(&self.sym.state(k, &t)), k, swap));
            }
        }
        best
    }

    /// What was found of `s`, in its own picture.
    pub fn find(&self, s: &State) -> Option<Start> {
        let at = quick(s) as usize % BITS;
        if self.may[at / 64].load(Relaxed) >> (at % 64) & 1 == 0 {
            return None;
        }
        let (key, k, swap) = self.name(s);
        let n = self.kept.read().unwrap_or_else(|p| p.into_inner()).get(&key).cloned()?;
        Some(self.seen(n, k, swap))
    }

    /// An entry as image `k` has it, with the fighters changed or not (either way round: an image of
    /// an image is the position itself).
    fn seen(&self, mut n: Start, k: usize, swap: bool) -> Start {
        for l in n.turns.iter_mut() {
            l.iter_mut().for_each(|m| m.0 = self.sym.turn(k, &m.0));
        }
        if swap {
            n.turns.swap(0, 1);
            n.value = -n.value;
        }
        n
    }

    /// Keeps what a search found, here and in the file.
    pub fn put(&self, s: &State, n: Start) {
        let (key, k, swap) = self.name(s);
        let mut n = self.seen(n, k, swap);
        n.turns.iter_mut().for_each(|l| l.retain(|m| m.1 >= LEAST));
        if !self.hold(key, quick(s), n.clone()) || self.path.is_empty() {
            return;
        }
        let side = |x: usize| -> Vec<Value> { n.turns[x].iter().map(|m| json!([turn_json(s.tick, &m.0, self.e), short(m.1), short(m.2)])).collect() };
        let line = json!({ "map": self.e.map.name, "net": self.net, "key": format!("{key:016x}"), "quick": quick(s), "tick": s.tick, "lines": n.lines, "value": short(n.value), "turns": [side(0), side(1)] });
        let mut f = self.file.lock().unwrap_or_else(|p| p.into_inner());
        if f.is_none() {
            *f = std::fs::OpenOptions::new().create(true).append(true).open(&self.path).ok();
        }
        if let Some(f) = f.as_mut() {
            let _ = writeln!(f, "{line}");
        }
    }
}

/// The searches kept for a map and a network, opened once by path.
pub fn shelf(e: &Engine, path: &str, net: &PvNet) -> Option<&'static Searched> {
    type Kept = HashMap<(String, String, usize), &'static Searched>;
    static ALL: Mutex<Option<Kept>> = Mutex::new(None);
    if path.is_empty() {
        return None;
    }
    let mut all = ALL.lock().unwrap_or_else(|p| p.into_inner());
    Some(*all.get_or_insert_with(HashMap::new).entry((e.map.name.clone(), path.to_string(), net.w.as_ptr() as usize)).or_insert_with(|| {
        // (a network is known by its numbers, not by the name of its file)
        let id = net.w.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, v| (h ^ v.to_bits() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29));
        Box::leak(Box::new(Searched::open(crate::storeplay::solver::lasting(e), path, &format!("{id:016x}"))))
    }))
}

/// Four places after the point do.
fn short(v: f32) -> f64 {
    (v as f64 * 1e4).round() / 1e4
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A position, its mirror images and those with the fighters changed are one, and what is
    /// found of each is in its own picture.
    #[test]
    fn every_image_finds_it() {
        let e: &'static Engine = Box::leak(Box::new(Engine::shipped("columns-21")));
        let mut s = e.new_match(5);
        for k in 0..12u8 {
            let mut l = [Vec::new(), Vec::new()];
            for x in 0..2 {
                victris_engine::pvnet::turns(e, &s, x, &mut l[x]);
            }
            e.step(&mut s, &[l[0][(7 * k as usize + 3) % l[0].len()], l[1][(5 * k as usize + 1) % l[1].len()]]);
        }
        let mut l = [Vec::new(), Vec::new()];
        for x in 0..2 {
            victris_engine::pvnet::turns(e, &s, x, &mut l[x]);
        }
        let b = Searched::open(e, "", "a");
        assert!(b.find(&s).is_none());
        let n = Start { lines: 5000, value: 0.25, turns: [0, 1].map(|x| vec![(l[x][0], 0.75, 0.3), (l[x][l[x].len() - 1], 0.25, 0.1)]) };
        b.put(&s, n.clone());
        assert_eq!(b.find(&s).unwrap(), n);
        for k in (0..4).filter(|k| b.sym.ok[*k]) {
            let m = b.sym.state(k, &s);
            assert_eq!(b.find(&m).unwrap(), b.seen(n.clone(), k, false), "image {k}");
            assert_eq!(b.find(&changed(&m)).unwrap(), b.seen(n.clone(), k, true), "image {k}, changed");
        }
        // fewer lines do not replace it
        b.put(&s, Start { lines: 10, value: 0.0, ..n.clone() });
        assert_eq!(b.find(&s).unwrap(), n);
    }
}
