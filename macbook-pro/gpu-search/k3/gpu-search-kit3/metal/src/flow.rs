//! The learned search as a steady flow (`flow.h`): one processor core goes down the tree, the graphics chip works out the new
//! positions in small batches. `Flow<Chip>` runs on anything that works batches out: the graphics chip (`on_gpu::Metal`) or
//! this processor (`Slow`, for checks and for games on other machines).

use crate::waves::{root, GAct, GNode};
use crate::*;
use victris_engine::pvnet::{Inputs, Pass, PvNet};
use victris_engine::RawTurn;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FlowHow {
    pub c: f32, pub fpu: f32,
    /// at most 1 + `cap` x its lines so far wait below a position
    pub cap: f32,
    pub depth: u32,
    /// lines waiting at once
    pub most: u32,
    /// pairs of turns worked out ahead for every position that a line waited for
    pub kids: u32,
    pub max_nodes: u32, pub max_acts: u32,
}
impl Default for FlowHow {
    fn default() -> FlowHow { FlowHow { c: 1.5, fpu: 0.2, cap: 0.25, depth: 80, most: 1024, kids: 1, max_nodes: 1_500_000, max_acts: 1_500_000 * 48 } }
}
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Told { pub lines: u32, pub at_once: u32, pub walks: u32, pub stopped: u32, pub asked: u32, pub ahead: u32, pub deep: u32, pub bad: u32 }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GAsk { pub id: u32, pub from: u32, pub code: [u32; 2] }
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GGot { pub v: f32, pub result: u32, pub acts: [u32; 2], pub len: [u32; 2], pub spare: [u32; 2] }

extern "C" {
    fn gs_flow(how: *const FlowHow, nodes: *mut GNode, pos: *mut GPos, acts: *mut GAct, hash: *mut u32, mask: u32) -> *mut std::ffi::c_void;
    fn gs_flow_close(f: *mut std::ffi::c_void);
    fn gs_flow_plant(f: *mut std::ffi::c_void);
    fn gs_flow_walk(f: *mut std::ffi::c_void, lines: i32) -> i32;
    fn gs_flow_batch(f: *mut std::ffi::c_void, out: *mut GAsk, most: u32) -> u32;
    fn gs_flow_wants(f: *const std::ffi::c_void) -> u32;
    fn gs_flow_settle(f: *mut std::ffi::c_void, asks: *const GAsk, got: *const GGot, n: u32);
    fn gs_flow_told(f: *const std::ffi::c_void, out: *mut Told, nodes: *mut u32, waiting: *mut u32);
    fn gs_flow_step(w: *const RawTables, pos: *mut GPos, asks: *const GAsk, got: *mut GGot, n: u32, idx: *mut u16, val: *mut f32, cnt: *mut u16);
    fn gs_flow_learn(w: *const RawTables, pos: *const GPos, aim: *const GAims, asks: *const GAsk, got: *mut GGot, n: u32, out: *const f32, even: f32, acts: *mut GAct, n_acts: *mut u32);
}

/// Where the tree lies, and who works positions out.
pub trait Chip {
    /// (positions of the tree, positions as the kernels have them, turns, the table of children)
    fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [u32]);
    fn tables(&mut self) -> &mut Tables;
    /// most positions of a batch
    fn batch(&self) -> usize;
    /// a new first position has been packed: forgets every list of turns, and takes over the tables as they are now
    fn clear(&mut self);
    /// where the next batch's asks go (one of `out` places, by turns)
    fn asks(&mut self, slot: usize) -> &mut [GAsk];
    fn start(&mut self, slot: usize, n: usize);
    /// whether the oldest batch is done; `wait`: come back only when it is
    fn done(&mut self, slot: usize, wait: bool) -> bool;
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]);
}

pub struct Flow<C: Chip> { pub chip: std::mem::ManuallyDrop<C>, f: *mut std::ffi::c_void, how: FlowHow, out: std::collections::VecDeque<(usize, usize)>, next: usize,
    /// batches, positions worked out, seconds the core stood waiting
    pub batches: u64, pub worked: u64, pub idle: f64 }
unsafe impl<C: Chip + Send> Send for Flow<C> {}
impl<C: Chip> Flow<C> {
    fn end(&mut self) { while let Some((s, _)) = self.out.pop_front() { self.chip.done(s, true); } unsafe { gs_flow_close(self.f) } }
    /// Gives the chip back, for a search with other settings.
    pub fn into_chip(mut self) -> C { self.end(); let c = unsafe { std::mem::ManuallyDrop::take(&mut self.chip) }; std::mem::forget(self); c }
}
impl<C: Chip> Drop for Flow<C> { fn drop(&mut self) { self.end(); unsafe { std::mem::ManuallyDrop::drop(&mut self.chip) } } }

pub const SLOTS: usize = 4;

impl<C: Chip> Flow<C> {
    pub fn new(mut chip: C, how: &FlowHow) -> Flow<C> {
        let t = chip.tree();
        assert!(t.0.len() >= how.max_nodes as usize && t.1.len() >= how.max_nodes as usize && t.2.len() >= how.max_acts as usize && t.3.len().is_power_of_two() && t.3.len() >= 2 * how.max_nodes as usize);
        let f = unsafe { gs_flow(how, t.0.as_mut_ptr(), t.1.as_mut_ptr(), t.2.as_mut_ptr(), t.3.as_mut_ptr(), t.3.len() as u32 - 1) };
        Flow { chip: std::mem::ManuallyDrop::new(chip), f, how: *how, out: Default::default(), next: 0, batches: 0, worked: 0, idle: 0.0 }
    }
    fn hand_over(&mut self) -> bool {
        let slot = self.next;
        let most = self.chip.batch();
        let n = unsafe { gs_flow_batch(self.f, self.chip.asks(slot).as_mut_ptr(), most as u32) } as usize;
        if n == 0 { return false; }
        self.chip.start(slot, n);
        self.out.push_back((slot, n));
        self.next = (slot + 1) % SLOTS;
        self.batches += 1;
        self.worked += n as u64;
        true
    }
    fn settle(&mut self) {
        let (slot, n) = self.out.pop_front().unwrap();
        let (a, g) = self.chip.answers(slot);
        unsafe { gs_flow_settle(self.f, a.as_ptr(), g.as_ptr(), n as u32) };
    }
    /// Forgets the tree and starts one at `s`.
    pub fn plant(&mut self, s: &State) -> Result<(), String> {
        while let Some((s, _)) = self.out.pop_front() { self.chip.done(s, true); }
        let p = self.chip.tables().pack(s)?;
        self.chip.tree().1[0] = p;
        self.chip.clear();
        unsafe { gs_flow_plant(self.f) };
        (self.batches, self.worked, self.idle) = (0, 0, 0.0);
        self.hand_over();
        self.chip.done(self.out[0].0, true);
        self.settle();
        Ok(())
    }
    pub fn told(&self) -> (Told, usize, usize) {
        let (mut t, mut n, mut w) = (Told::default(), 0, 0);
        unsafe { gs_flow_told(self.f, &mut t, &mut n, &mut w) };
        (t, n as usize, w as usize)
    }
    /// Lines until `lines` more have their result, the tree is full or `time` seconds are over; `ahead` batches out at once.
    /// Lines still waiting at the end get their results too.
    pub fn run(&mut self, lines: u32, time: f64, ahead: usize) {
        assert!((1..=SLOTS).contains(&ahead));
        let t0 = std::time::Instant::now();
        let to = self.told().0.lines.saturating_add(lines);
        let (mut over, mut waited) = (false, false);
        loop {
            while !self.out.is_empty() && (waited || self.chip.done(self.out[0].0, false)) {  // (`waited`: seen done below already; asking again would take the next one's word, or wait for ever)
                self.settle();
                waited = false;
                over = over || t0.elapsed().as_secs_f64() >= time || self.told().0.lines >= to || self.told().1 >= self.how.max_nodes as usize;
            }
            if over { break; }
            if self.out.len() < ahead && unsafe { gs_flow_wants(self.f) } > 0 && self.hand_over() { continue; }
            if unsafe { gs_flow_walk(self.f, 8) } == 0 {
                if self.out.len() < ahead && self.hand_over() { continue; }
                if self.out.is_empty() { break; }
                let t1 = std::time::Instant::now();
                self.chip.done(self.out[0].0, true);
                self.idle += t1.elapsed().as_secs_f64();
                waited = true;
            }
        }
        // the lines that still wait
        loop {
            while !self.out.is_empty() { self.chip.done(self.out[0].0, true); self.settle(); }
            if self.told().2 == 0 || !self.hand_over() { break; }
        }
    }
    pub fn root(&mut self) -> [Vec<(RawTurn, u32, f32)>; 2] { let t = self.chip.tree(); root(t.0, t.2, 0) }
}

/// This processor in the graphics chip's place. `lag`: a batch counts as done only when it has been asked after that many times.
/// `spent`: seconds spent on batches.
pub struct Slow<'a> {
    net: &'a PvNet, pub t: Tables, pub aim: GAims, pub lag: usize, pub spent: f64, asked: usize, even: f32, size: usize,
    nodes: Vec<GNode>, pos: Vec<GPos>, acts: Vec<GAct>, hash: Vec<u32>, n_acts: u32, asks: Vec<Vec<GAsk>>, got: Vec<Vec<GGot>>, idx: Vec<u16>, val: Vec<f32>, cnt: Vec<u16>, out: Vec<f32>, x: Inputs, p: Pass,
}
impl<'a> Slow<'a> {
    pub fn new(net: &'a PvNet, t: Tables, how: &FlowHow, size: usize, lag: usize) -> Slow<'a> {
        let n = how.max_nodes as usize;
        Slow { net, t, aim: GAims::default(), lag, spent: 0.0, asked: 0, even: 0.05, size, nodes: vec![GNode::default(); n], pos: vec![GPos::default(); n], acts: vec![GAct::default(); how.max_acts as usize], hash: vec![0; (2 * n).next_power_of_two()], n_acts: 0,
            asks: vec![vec![GAsk::default(); size]; SLOTS], got: vec![vec![GGot::default(); size]; SLOTS], idx: vec![0; 2 * size * CAPIN], val: vec![0.0; 2 * size * CAPIN], cnt: vec![0; 2 * size], out: vec![0.0; 2 * size * OUT], x: Inputs::default(), p: Pass::default() }
    }
}
impl Chip for Slow<'_> {
    fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [u32]) { (&mut self.nodes, &mut self.pos, &mut self.acts, &mut self.hash) }
    fn tables(&mut self) -> &mut Tables { &mut self.t }
    fn batch(&self) -> usize { self.size }
    fn clear(&mut self) { self.n_acts = 0; }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] { &mut self.asks[slot] }
    fn start(&mut self, slot: usize, n: usize) {
        let t0 = std::time::Instant::now();
        let w = self.t.raw();
        unsafe { gs_flow_step(&w, self.pos.as_mut_ptr(), self.asks[slot].as_ptr(), self.got[slot].as_mut_ptr(), n as u32, self.idx.as_mut_ptr(), self.val.as_mut_ptr(), self.cnt.as_mut_ptr()) };
        for v in 0..2 * n {
            let k = self.cnt[v] as usize;
            (self.x.n, self.x.n0, self.x.n1) = (k, k, k);
            self.x.idx[..k].copy_from_slice(&self.idx[v * CAPIN..][..k]);
            self.x.val[..k].copy_from_slice(&self.val[v * CAPIN..][..k]);
            self.net.forward(&self.x, &mut self.p);
            self.out[v * OUT] = self.p.g;
            self.out[v * OUT + 1..][..68].copy_from_slice(&self.p.logits);
        }
        unsafe { gs_flow_learn(&w, self.pos.as_ptr(), &self.aim, self.asks[slot].as_ptr(), self.got[slot].as_mut_ptr(), n as u32, self.out.as_ptr(), self.even, self.acts.as_mut_ptr(), &mut self.n_acts) };
        self.spent += t0.elapsed().as_secs_f64();
    }
    fn done(&mut self, _: usize, wait: bool) -> bool {
        self.asked += 1;
        if wait || self.asked > self.lag { self.asked = 0; return true; }
        false
    }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) { (&self.asks[slot], &self.got[slot]) }
}

/// The graphics chip.
#[cfg(gpu)]
pub mod on_gpu {
    use super::*;
    use crate::gpu::*;
    use crate::waves::GCfg;
    pub struct Metal {
        pub g: Gpu, t: Tables, size: usize, h: [u32; 2],
        pub aim: Buf<GAims>, _cfg: Buf<GCfg>, n_acts: Buf<u32>, nodes: Vec<GNode>, hash: Vec<u32>, pos: Buf<GPos>, acts: Buf<GAct>, asks: Buf<GAsk>, got: Buf<GGot>, extra: Extra,
    }
    unsafe impl Send for Metal {}
    impl Metal {
        /// None (and the compiler's words on stderr) when there is no GPU or the kernels do not compile. `size`: most positions of a batch.
        pub fn open(net: &PvNet, t: Tables, how: &FlowHow, size: usize) -> Option<Metal> {
            let (size, n) = (size.next_multiple_of(16), how.max_nodes as usize);
            assert!(size * SLOTS < 65536);
            let g = Gpu::open(&[HEAD, GS, NET, FLOW], &[("H1", net.h1), ("H2", net.h2), ("OUT", OUT), ("NV", 2 * size), ("ROWS", t.n_rows())], &["f_step", "f_read", "first", "second", "third", "f_learn"])?;
            let extra = g.tables(&t);
            let _ = g.net(net, &t, 2 * size);
            let cfg = GCfg { even: 0.05, max_acts: how.max_acts, ..GCfg::default() };
            Some(Metal { size, h: [net.h1 as u32, net.h2 as u32], aim: g.shared(9, 1), _cfg: g.hold(10, &[cfg]), n_acts: g.shared(11, 1), nodes: vec![GNode::default(); n], hash: vec![0; (2 * n).next_power_of_two()], pos: g.shared(14, n), acts: g.shared(15, how.max_acts as usize),
                asks: g.shared(18, size * SLOTS), got: g.shared(19, size * SLOTS), extra, t, g })
        }
        /// the steps of a batch of `n` positions in place `slot`
        pub fn steps(&self, slot: usize, n: usize) -> [Cmd; 6] {
            let (n, v, one) = (n as u32, 2 * n as u32, [32, 1, 1]);
            let mut c = [Cmd::new(0, [n.div_ceil(32), 1, 1], one), Cmd::new(1, [v.div_ceil(32), 1, 1], one), Cmd::new(2, [self.h[0] / 128, v.div_ceil(4), 1], [32, 4, 1]), Cmd::new(3, [self.h[1] / 32, v.div_ceil(32), 1], one), Cmd::new(4, [OUT as u32 / 24, v.div_ceil(32), 1], one), Cmd::new(5, [v, 1, 1], one)];
            for c in &mut c { c.value = (slot * self.size) as u32 | n << 16; }
            c
        }
    }
    impl Chip for Metal {
        fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [u32]) { (&mut self.nodes, &mut self.pos, &mut self.acts, &mut self.hash) }
        fn tables(&mut self) -> &mut Tables { &mut self.t }
        fn batch(&self) -> usize { self.size }
        fn clear(&mut self) {
            self.n_acts[0] = 0;
            self.extra.renew(&self.t);
        }
        fn asks(&mut self, slot: usize) -> &mut [GAsk] { &mut self.asks[slot * self.size..][..self.size] }
        fn start(&mut self, slot: usize, n: usize) { self.g.go(&self.steps(slot, n), 1); }
        fn done(&mut self, _: usize, wait: bool) -> bool { self.g.poll(wait) }
        fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) { (&self.asks[slot * self.size..][..self.size], &self.got[slot * self.size..][..self.size]) }
    }
}
