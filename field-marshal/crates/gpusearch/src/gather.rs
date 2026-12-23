//! The store moved together on the GPU (`gather.metal`), for `Waves::make_room`: what lies under the root and has lists goes to
//! the front of the store, or of that the positions that the most lines went through, while the core only waits for it.

use crate::flow::Lost;
use crate::gpu::*;
use crate::ocean::Step;
use crate::wave::*;
use std::ffi::c_void;
use std::mem::{offset_of, size_of};

const NAMES: [&str; 10] = ["g_clear", "g_clear_what", "g_mark", "g_least", "g_count", "g_sum", "g_number", "g_out", "g_home", "g_turns"];
/// `BLOCK` and `COUNTS` in `gather.metal`.
const BLOCK: u32 = 1024;
const COUNTS: u32 = 4096;

/// What is to stay.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Gathering { pub value: u32, pub n: u32, pub root: u32, pub most: u32, pub most_acts: u32, pub turn: u32, pub mask: u32, pub level: u32 }
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Got { least: u32, m: u32, acts: u32, spare: u32, args: [[u32; 4]; 2] }

pub(crate) struct Gather {
    g: Gpu,
    got: Buf<Got>,
    most: u32,
    most_acts: u32,
    /// the GPU gave an error instead of an answer
    broke: bool,
    /// for tests: it gives up after so many seconds, whatever `go` is told
    pub patience: Option<f64>,
}
impl Gather {
    /// `kernels`: all that `gather.metal` builds on; `lent`: the store's buffers with their slots, which are `of`'s.
    pub fn open(of: &Gpu, defs: &[(&str, usize)], kernels: &str, lent: &[(i32, i32)], how: &WaveHow) -> Result<Gather, String> {
        let g = Gpu::open(defs, &format!("{kernels}\n{}", include_str!("gather.metal")), &NAMES, false)?;
        for &(slot, id) in lent { unsafe { gm_lend(of.0, id, g.0, slot) }; }
        let (most, most_acts) = how.stay();
        let (most, most_acts) = (most as u32, most_acts as u32);
        let (n, m) = (how.nodes as usize, most as usize + 1);
        // whether a position stays, its new number, the positions and turns there are by their lines, and those of each block; then
        // what stays, and where its lists go
        for (slot, bytes) in [(0, n * 4), (1, n * 4), (2, 8 * COUNTS as usize), (3, (n / BLOCK as usize + 1) * 8), (4, m * size_of::<WNode>()), (5, m * size_of::<crate::GPos>()), (6, (most_acts as usize + 1) * 128), (7, m * 4)] {
            g.buffer(slot, bytes, true)?;
        }
        let got = g.shared(8, 1)?;
        Ok(Gather { g, got, most, most_acts, broke: false, patience: None })
    }
    /// After a loss: whether nothing of it is with the GPU any more, so that nothing goes over the tree that is planted next.
    pub fn back(&mut self) -> bool {
        let all = unsafe { gm_out(self.g.0) == 0 };
        if all && std::mem::take(&mut self.broke) { unsafe { gm_anew(self.g.0) }; }
        all
    }
    pub fn stay_ready(&self) { unsafe { gm_ready(self.g.0) } }
    fn steps(&self, n: u32) -> Vec<Step> {
        let s = |k: i32, groups: u32| Step { kernel: k, args: -1, level: 0, wave: 0, groups: [groups, 1, 1], threads: [32, 1, 1], with: 0 };
        let by = |k: i32, at: usize| Step { args: (offset_of!(Got, args) + 16 * at) as i32, ..s(k, 0) };
        let one = Step { threads: [1; 3], ..s(3, 1) };
        let blocks = n.div_ceil(BLOCK);
        vec![s(0, COUNTS / 16), s(1, n.div_ceil(32)), s(2, n.div_ceil(32)), one, s(4, blocks), s(5, 1), s(6, blocks), by(7, 0), by(8, 0), by(9, 1)]
    }
    /// Gives up after `patience` seconds. How many positions stayed, and where the turns after theirs begin (in ACT_STEPs).
    pub fn go(&mut self, mut ask: Gathering, patience: f64) -> Result<(u32, u32), Lost> {
        (ask.most, ask.most_acts) = (self.most, self.most_acts);
        let steps = self.steps(ask.n);
        self.got[0].m = 0;
        unsafe { gm_wave(self.g.0, &ask as *const Gathering as *const c_void, size_of::<Gathering>(), offset_of!(Gathering, level), steps.as_ptr(), steps.len() as i32, self.got.id, 0) };
        let patience = self.patience.unwrap_or(patience);
        match unsafe { gm_poll(self.g.0, patience, patience) } {
            1 => {}
            r => {
                self.broke |= r == -1;
                return Err(Lost);
            }
        }
        Ok((self.got[0].m, self.got[0].acts))
    }
    /// For measuring: the seconds each step takes.
    pub fn time(&mut self, mut ask: Gathering) -> Result<Vec<(String, f64)>, Lost> {
        (ask.most, ask.most_acts) = (self.most, self.most_acts);
        let steps = self.steps(ask.n);
        let mut t = vec![0.0; steps.len()];
        let ok = unsafe { gm_wave_time(self.g.0, &ask as *const Gathering as *const c_void, size_of::<Gathering>(), offset_of!(Gathering, level), steps.as_ptr(), steps.len() as i32, self.got.id, t.as_mut_ptr()) };
        if ok == 1 { Ok(NAMES.iter().map(|n| n.to_string()).zip(t).collect()) } else { Err(Lost) }
    }
}
