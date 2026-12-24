#![allow(dead_code)]
//! What several of these tests need.

use victris_engine::pvnet::PvNet;
use victris_engine::{Engine, RawTurn, State};
use victris_gpusearch::chip::{Chip, GAct, GAsk, GGot, Lost, NONE, SLOTS};
use victris_gpusearch::lines::Lines;
use victris_gpusearch::{GAims, GPos, Tables};

pub const MAPS: [&str; 3] = ["arena-21", "columns-21", "pillars-21"];

/// The network of map `map`. GPUSEARCH_NETS: from another folder than the one in the repository.
pub fn net(map: &str) -> PvNet {
    let dir = std::env::var("GPUSEARCH_NETS").unwrap_or(format!("{}/../../models/pv", env!("CARGO_MANIFEST_DIR")));
    PvNet::load(std::path::Path::new(&format!("{dir}/{map}.json"))).unwrap().widened()
}
pub fn tables(e: &Engine) -> Tables {
    Tables::new(e, true).unwrap()
}

pub type Root = [Vec<(RawTurn, u32, f32)>; 2];
/// The turn of each fighter with the most lines.
pub fn best(root: &Root) -> [RawTurn; 2] {
    [0, 1].map(|x| root[x].iter().max_by_key(|a| a.1).unwrap().0)
}
/// Every line that the root has went on with a turn of each fighter, and their results are the root's.
pub fn adds_up<C: Chip>(l: &Lines<C>) {
    let told = l.told();
    assert!(told.bad == 0, "{told:?}");
    for (x, list) in l.root().iter().enumerate() {
        let (n, w): (u32, f64) = list.iter().fold((0, 0.0), |(n, w), t| (n + t.1, w + t.1 as f64 * t.2 as f64));
        let worth = [1.0, -1.0][x] * w / n.max(1) as f64;
        assert!(n == l.visits() && (n == 0 || (worth - l.value() as f64).abs() < 2e-3), "fighter {x}: {n} lines of {}, worth {worth} of {}", l.visits(), l.value());
    }
}

/// A chip that writes down what it was asked and what it answered, each batch once it is done.
pub struct Noted<C> {
    pub chip: C,
    pub said: Vec<(GAsk, GGot)>,
    many: [usize; SLOTS],
}
impl<C: Chip> Noted<C> {
    pub fn new(chip: C) -> Noted<C> { Noted { chip, said: Vec::new(), many: [0; SLOTS] } }
}
impl<C: Chip> Chip for Noted<C> {
    fn turn_to(&mut self, map: usize) { self.chip.turn_to(map) }
    fn store(&mut self) -> (&mut [GPos], &mut [GAct]) { self.chip.store() }
    fn tables(&mut self) -> &mut Tables { self.chip.tables() }
    fn aims(&mut self) -> &mut GAims { self.chip.aims() }
    fn batch(&self) -> usize { self.chip.batch() }
    fn good(&self) -> usize { self.chip.good() }
    fn clear(&mut self) {
        self.said.clear();
        self.chip.clear();
    }
    fn lists_from(&mut self, _: [u32; SLOTS]) { panic!("moved together: what was said is no longer where it was") }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] { self.chip.asks(slot) }
    fn start(&mut self, slot: usize, n: usize) {
        self.many[slot] = n;
        self.chip.start(slot, n)
    }
    fn hasty(&mut self, patience: Option<f64>) { self.chip.hasty(patience) }
    fn done(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> {
        let r = self.chip.done(slot, wait)?;
        if r {
            let n = std::mem::take(&mut self.many[slot]);
            let (asks, got) = self.chip.answers(slot);
            self.said.extend(asks[..n].iter().zip(got).map(|(a, g)| (*a, *g)));
        }
        Ok(r)
    }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) { self.chip.answers(slot) }
    fn early(&self) -> bool { self.chip.early() }
    fn valued(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> { self.chip.valued(slot, wait) }
    fn flush(&mut self) { self.chip.flush() }
    fn back(&mut self) -> bool { self.chip.back() }
    fn stay_ready(&mut self) { self.chip.stay_ready() }
}

/// A batch all the way through; what the chip says of each position: value, how the game stands, both lists with their shares, the position.
pub fn answered(c: &mut dyn Chip, slot: usize, asks: &[GAsk]) -> Vec<(f32, u32, [Vec<(u32, f32)>; 2], GPos)> {
    c.asks(slot)[..asks.len()].copy_from_slice(asks);
    c.start(slot, asks.len());
    if c.early() {
        while !c.valued(slot, 0.01).unwrap() {}
    }
    while !c.done(slot, 0.01).unwrap() {}
    let got = c.answers(slot).1[..asks.len()].to_vec();
    let (pos, acts) = c.store();
    got.iter().zip(asks).map(|(g, a)| (g.v, g.result, [0, 1].map(|x| acts[g.acts[x] as usize..][..g.len[x] as usize].iter().map(|t| (t.code, t.prior)).collect()), pos[a.id as usize])).collect()
}
/// The position alone, as the first of a new tree.
pub fn first(c: &mut dyn Chip, map: usize, s: &State) -> (f32, u32, [Vec<(u32, f32)>; 2], GPos) {
    c.turn_to(map);
    let at = c.tables().pack(s).unwrap();
    c.store().0[0] = at;
    c.clear();
    answered(c, 0, &[GAsk { id: 0, from: NONE, code: [0; 2] }]).remove(0)
}
