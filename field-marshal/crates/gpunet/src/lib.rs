//! victris-gpunet: a learned network (`pvnet`) read on the GPU, many positions at a time, for
//! `Search::iterate_batched`.
//!
//! macOS only (Metal 4, so macOS 26). [`GpuNet::open`] checks the GPU's answers against the
//! processor's before it hands the reader out, and says why when it cannot be used. Nothing
//! here ends the process or waits for the GPU: a batch that breaks or never comes back is the
//! caller's to give up on (`Batched::gave_up`), and `GpuNet::rested` says when the reader may be
//! used again.

use victris_engine::pvnet::{Inputs, PvNet, CLASSES};
use victris_engine::pvsearch::Reader;

/// Inputs of one view a row holds: all an `Inputs` can.
const PAD: usize = victris_engine::pvnet::CAP;
/// Positions a slot holds.
pub const ROOM: usize = 256;

#[cfg(gpunet)]
mod sys {
    use std::ffi::c_void;
    extern "C" {
        pub fn gpunet_open(h1: i32, h2: i32, out: i32, pad: i32, wide: i32, w: *const *const f32, n: *const usize) -> *mut c_void;
        pub fn gpunet_slot(net: *mut c_void, cap: i32, ptrs: *mut *mut c_void) -> *mut c_void;
        pub fn gpunet_go(net: *mut c_void, slot: *mut c_void, n: i32);
        pub fn gpunet_state(slot: *mut c_void) -> i32;
        pub fn gpunet_clear(slot: *mut c_void);
    }
}
#[cfg(not(gpunet))]
#[allow(clippy::missing_safety_doc)]
mod sys {
    use std::ffi::c_void;
    pub unsafe fn gpunet_open(_: i32, _: i32, _: i32, _: i32, _: i32, _: *const *const f32, _: *const usize) -> *mut c_void { std::ptr::null_mut() }
    pub unsafe fn gpunet_slot(_: *mut c_void, _: i32, _: *mut *mut c_void) -> *mut c_void { std::ptr::null_mut() }
    pub unsafe fn gpunet_go(_: *mut c_void, _: *mut c_void, _: i32) {}
    pub unsafe fn gpunet_state(_: *mut c_void) -> i32 { -1 }
    pub unsafe fn gpunet_clear(_: *mut c_void) {}
}

struct Slot {
    p: *mut std::ffi::c_void,
    /// input numbers, input values, inputs a view, answers
    b: [*mut std::ffi::c_void; 4],
}

/// A network on the GPU. Lives as long as the process (its buffers are never freed).
pub struct GpuNet {
    p: *mut std::ffi::c_void,
    slots: Vec<Slot>,
    /// numbers a view's answer takes, with the padding
    out: usize,
    /// inputs the network reads
    seen: usize,
}
// The buffers are shared memory. `Reader`'s contract (a view is written by one thread, before
// its batch goes; answers are read after it is back) keeps every use of them apart.
unsafe impl Send for GpuNet {}
unsafe impl Sync for GpuNet {}

impl GpuNet {
    /// Puts `net` on the GPU with `slots` batches of `ROOM` positions, and checks 64 positions'
    /// worth of answers against the processor's. Takes about a second (the kernels are compiled).
    pub fn open(net: &PvNet, slots: usize) -> Result<GpuNet, String> {
        if cfg!(not(gpunet)) {
            return Err("built without the GPU reader".into());
        }
        if net.h1 % 32 != 0 || net.h2 % 64 != 0 {
            return Err(format!("layers of {} and {}: the first has to be a multiple of 32, the second of 64", net.h1, net.h2));
        }
        let l = net.layout();
        // the score and the numbers for the kinds of turn as one output layer, padded to a multiple of 24
        let out = (1 + CLASSES).div_ceil(24) * 24;
        let (mut w3, mut b3) = (vec![0.0f32; net.h2 * out], vec![0.0f32; out]);
        b3[0] = net.w[l.vb];
        b3[1..=CLASSES].copy_from_slice(&net.w[l.pb..l.pb + CLASSES]);
        for i in 0..net.h2 {
            w3[i * out] = net.w[l.vw + i];
            w3[i * out + 1..i * out + 1 + CLASSES].copy_from_slice(&net.w[l.tp + i * CLASSES..l.tp + (i + 1) * CLASSES]);
        }
        let parts: [&[f32]; 6] = [&net.w[l.t1..l.b1], &net.w[l.b1..l.t2], &net.w[l.t2..l.b2], &net.w[l.b2..l.vw], &w3, &b3];
        let (ps, ns): (Vec<*const f32>, Vec<usize>) = parts.iter().map(|p| (p.as_ptr(), p.len())).unzip();
        let p = unsafe { sys::gpunet_open(net.h1 as i32, net.h2 as i32, out as i32, PAD as i32, 1, ps.as_ptr(), ns.as_ptr()) };
        if p.is_null() {
            return Err("Metal did not take the kernels".into());
        }
        let slots = (0..slots)
            .map(|_| {
                let mut b = [std::ptr::null_mut(); 4];
                let s = unsafe { sys::gpunet_slot(p, 2 * ROOM as i32, b.as_mut_ptr()) };
                Slot { p: s, b }
            })
            .collect::<Vec<_>>();
        if slots.iter().any(|s| s.p.is_null() || s.b.iter().any(|b| b.is_null())) {
            return Err("no memory for the batches".into());
        }
        let g = GpuNet { p, slots, out, seen: net.n_in };
        g.check(net)?;
        Ok(g)
    }

    /// Every slot reads views of made-up inputs; the answers have to be the processor's.
    fn check(&self, net: &PvNet) -> Result<(), String> {
        let mut rng = victris_engine::pvsearch::Rng::new(7);
        let mut pass = victris_engine::pvnet::Pass::default();
        for k in 0..self.slots.len() {
            let mut want = Vec::new();
            for v in 0..128 {
                let mut x = Inputs::default();
                let step = net.n_in / 64;
                for i in 0..60 {
                    x.idx[i] = (i * step + rng.below(step)) as u16;
                    x.val[i] = rng.unit() as f32;
                }
                (x.n, x.n0, x.n1, x.n2) = (60, 60, 60, 60);
                self.put(k, v, &x);
                net.forward(&x, &mut pass);
                want.push((pass.g, pass.logits));
            }
            self.go(k, want.len());
            let t = std::time::Instant::now();
            while !self.done(k) {
                if self.failed() || t.elapsed().as_secs() >= 5 {
                    return Err("the GPU did not answer".into());
                }
                std::thread::sleep(std::time::Duration::from_micros(200));
            }
            let mut o = [0.0f32; 1 + CLASSES];
            for (v, w) in want.iter().enumerate() {
                self.out(k, v, &mut o);
                let far = (0..CLASSES).map(|c| (o[1 + c] - w.1[c]).abs()).fold((o[0] - w.0).abs(), f32::max);
                // (half floats inside: a hundredth is usual. Not a number fails too.)
                if !(far < 0.1) {
                    return Err(format!("the GPU's answer is {far} away from the processor's"));
                }
            }
        }
        Ok(())
    }

    /// Whether no batch is out, so that a search may start; broken ones are forgotten.
    pub fn rested(&self) -> bool {
        let rested = self.slots.iter().all(|s| unsafe { sys::gpunet_state(s.p) } != 0);
        if rested {
            for s in &self.slots {
                unsafe { sys::gpunet_clear(s.p) };
            }
        }
        rested
    }
}

impl Reader for GpuNet {
    fn slots(&self) -> usize {
        self.slots.len()
    }
    fn room(&self) -> usize {
        ROOM
    }
    fn put(&self, k: usize, v: usize, x: &Inputs) {
        // (an older network's inputs come first; those it does not read are left out)
        let n = (0..x.n.min(PAD)).take_while(|i| (x.idx[*i] as usize) < self.seen).count();
        let b = &self.slots[k].b;
        assert!(v < 2 * ROOM);
        unsafe {
            std::ptr::copy_nonoverlapping(x.idx.as_ptr(), (b[0] as *mut u16).add(v * PAD), n);
            std::ptr::copy_nonoverlapping(x.val.as_ptr(), (b[1] as *mut f32).add(v * PAD), n);
            *(b[2] as *mut u16).add(v) = n as u16;
        }
    }
    fn go(&self, k: usize, views: usize) {
        unsafe { sys::gpunet_go(self.p, self.slots[k].p, views as i32) }
    }
    fn done(&self, k: usize) -> bool {
        unsafe { sys::gpunet_state(self.slots[k].p) == 1 }
    }
    fn failed(&self) -> bool {
        self.slots.iter().any(|s| unsafe { sys::gpunet_state(s.p) } < 0)
    }
    fn out(&self, k: usize, v: usize, to: &mut [f32; 1 + CLASSES]) {
        assert!(v < 2 * ROOM);
        unsafe { std::ptr::copy_nonoverlapping((self.slots[k].b[3] as *const f32).add(v * self.out), to.as_mut_ptr(), 1 + CLASSES) }
    }
}
