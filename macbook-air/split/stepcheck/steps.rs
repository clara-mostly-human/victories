//! (test copy) Every step of a wave on this processor and, from the same memory, on the GPU; then the two are compared.
use super::*;
#[repr(C)] #[derive(Clone, Copy, Debug, Default)]
pub struct Same { pub items: u32, pub other: u32, pub far: f32, pub what: [u32; 8] }
extern "C" {
    fn gs_one(w: *const RawTables, at: *const WaveAt, a: *const WAsk, aim: *const GAims, step: i32, out: *const f32);
    fn gs_groups(n: *const WCount, step: i32) -> u32;
    fn gs_same(step: i32, a: *const WaveAt, b: *const WaveAt, ask: *const WAsk, s: *mut Same);
    fn st_open(src: *const std::ffi::c_char) -> i32;
    fn st_buffer(slot: i32, bytes: usize) -> *mut u8;
    fn st_run(name: *const std::ffi::c_char, groups: u32) -> f64;
}
pub const NAMES: [&str; 5] = ["w_split", "w_walk", "w_lists", "w_leaf", "w_back"];
pub struct Twice<'a> { pub slow: Slow<'a>, gpu: [(*mut u8, usize); 31], ready: bool, pub said: [Same; 5], pub secs: [f64; 5], pub runs: [u32; 5], pub loud: u32, splits: u32, nine: Vec<u32> }
fn bytes<T>(v: &[T]) -> (*const u8, usize) { (v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
impl<'a> Twice<'a> {
    pub fn new(slow: Slow<'a>) -> Self {
        let p = if std::env::var_os("STEPS_PRAGMA").is_some() { "#pragma METAL fp math_mode(safe)\n#pragma METAL fp contract(off)\n" } else { "" };
        let src = std::ffi::CString::new(include_str!("steps.metal").replace("//PRAGMA\n", p)).unwrap();
        assert!(unsafe { st_open(src.as_ptr()) } == 1, "the kernels do not compile");
        Twice { slow, gpu: [(std::ptr::null_mut(), 0); 31], ready: false, said: Default::default(), secs: [0.0; 5], runs: [0; 5], loud: 12, splits: std::env::var("GPUSEARCH_SPLITS").ok().and_then(|v| v.parse().ok()).unwrap_or(96), nine: vec![0; PLACES + PLACES * PLACE_VIEWS * 4] }
    }
    // slot, memory of the processor's side
    fn parts(&self) -> Vec<(i32, (*const u8, usize))> {
        let s = &self.slow;
        vec![(10, bytes(std::slice::from_ref(&*s.cfg))), (11, bytes(std::slice::from_ref(&*s.count))), (12, bytes(std::slice::from_ref(&*s.fresh))), (13, bytes(&s.seen)), (15, bytes(&s.pos)), (14, bytes(&s.nodes)), (16, bytes(&s.acts)), (17, bytes(&s.kids)), (20, bytes(&s.boards)), (19, bytes(&s.rows)), (18, bytes(&s.scratch)),
             (22, bytes(&s.idx)), (23, bytes(&s.val)), (24, bytes(&s.cnt)), (29, bytes(&s.out)), (21, bytes(&self.nine)), (9, bytes(std::slice::from_ref(&s.aim)))]
    }
    fn at(&mut self) -> WaveAt { let s = &mut self.slow; WaveAt { cfg: &mut *s.cfg, count: &mut *s.count, nodes: s.nodes.as_mut_ptr(), pos: s.pos.as_mut_ptr(), acts: s.acts.as_mut_ptr(), kids: s.kids.as_mut_ptr(), boards: s.boards.as_mut_ptr(), rows: s.rows.as_mut_ptr(), fresh: &mut *s.fresh, seen: s.seen.as_mut_ptr(), away: s.away.as_mut_ptr(), filled: s.filled.as_mut_ptr(), scratch: s.scratch.as_mut_ptr() as *mut u8, idx: s.idx.as_mut_ptr(), val: s.val.as_mut_ptr(), cnt: s.cnt.as_mut_ptr() } }
    fn put(&mut self, slot: i32, from: (*const u8, usize)) {
        let g = &mut self.gpu[slot as usize];
        if g.1 != from.1 { *g = (unsafe { st_buffer(slot, from.1.max(16)) }, from.1); }
        unsafe { std::ptr::copy_nonoverlapping(from.0, g.0, from.1) };
    }
    fn step(&mut self, step: usize, ask: &WAsk) {
        let w = self.slow.maps[self.slow.now].1.raw();
        let groups = if step == 0 { self.splits } else { unsafe { gs_groups(&*self.slow.count, step as i32) } };
        for (slot, m) in self.parts() { self.put(slot, m); }
        self.put(30, bytes(std::slice::from_ref(ask)));
        if groups > 0 {
            let name = std::ffi::CString::new(NAMES[step]).unwrap();
            let t = unsafe { st_run(name.as_ptr(), groups) };
            assert!(t >= 0.0, "{} failed", NAMES[step]);
            self.secs[step] += t; self.runs[step] += 1;
        }
        let at = self.at();
        let mut other = Same::default();
        let g = |k: usize| self.gpu[k].0;
        let there = WaveAt { cfg: g(10) as _, count: g(11) as _, nodes: g(14) as _, pos: g(15) as _, acts: g(16) as _, kids: g(17) as _, boards: g(20) as _, rows: g(19) as _, fresh: g(12) as _, seen: g(13) as _, away: std::ptr::null_mut(), filled: std::ptr::null_mut(), scratch: g(18) as _, idx: g(22) as _, val: g(23) as _, cnt: g(24) as _ };
        let (aim, out) = (self.slow.aim, self.slow.out.as_ptr());
        unsafe {
            let before = (*self.slow.count, *self.slow.fresh);
            // the GPU always lists three groups for the inputs that hang on tiles alone: once so to compare, once more as this processor's network reads them
            let mut three = self.slow.maps[self.slow.now].1.raw(); three.sums = 1;
            gs_one(if step == 3 { &three } else { &w }, &at, ask, &aim, step as i32, out);
            gs_same(step as i32, &at, &there, ask, &mut other);
            if step == 3 {
                *self.slow.fresh = before.1;
                let n = *self.slow.count;
                *self.slow.count = WCount { nodes: n.nodes, bad: n.bad, ..before.0 };
                gs_one(&w, &at, ask, &aim, 5, out);
            }
        }
        if other.other > 0 && self.loud > 0 { self.loud -= 1; println!("  wave {}, {}: {} of {} not the same, by kind {:?}", self.slow.count.now, NAMES[step], other.other, other.items, other.what); }
        let s = &mut self.said[step];
        s.items += other.items; s.other += other.other; s.far = s.far.max(other.far);
        for k in 0..8 { s.what[k] += other.what[k]; }
    }
}
impl Sea for Twice<'_> {
    fn turn_to(&mut self, map: usize) { self.slow.turn_to(map); self.ready = false; }
    fn store(&mut self) -> Store<'_> { self.slow.store() }
    fn tables(&mut self) -> &mut Tables { self.slow.tables() }
    fn repack(&mut self) { self.ready = false; }
    fn aims(&mut self) -> &mut GAims { self.slow.aims() }
    fn go(&mut self, ask: &WAsk, plant: bool) {
        if plant { return self.slow.go(ask, true); }
        if !self.ready {
            let t = &self.slow.maps[self.slow.now].1;
            let all = [(0, bytes(std::slice::from_ref(&t.rules))), (1, bytes(&t.walls)), (2, bytes(&t.free)), (3, bytes(&t.los)), (4, bytes(&t.near)), (5, bytes(&t.sweeps)), (6, bytes(&t.dirs)), (7, bytes(&t.reach)), (8, bytes(&t.bounce))];
            for (s, m) in all { self.put(s, m); }
            self.ready = true;
        }
        unsafe { gs_wave_h2 = 256; gs_wave_salt = 0; }
        let ask = &WAsk { now: self.slow.count.now.wrapping_add(1), ..*ask };
        for k in 0..4 { self.step(k, ask); }
        let s = &mut self.slow;
        let net = s.maps[s.now].0;
        for r in 0..s.fresh.n as usize {
            let v = s.seen[r][3] as usize;
            let k = s.cnt[v] as usize;
            (s.x.n, s.x.n0, s.x.n1) = (k, k, k);
            s.x.idx[..k].copy_from_slice(&s.idx[v * CAPIN..][..k]);
            s.x.val[..k].copy_from_slice(&s.val[v * CAPIN..][..k]);
            net.forward(&s.x, &mut s.p);
            s.out[r * OUT] = s.p.g;
            s.out[r * OUT + 1..][..CLASSES].copy_from_slice(&s.p.logits);
        }
        self.step(4, ask);
    }
    fn done(&mut self, _: f64) -> Result<bool, Lost> { Ok(true) }
    fn back(&mut self) -> bool { true }
}
