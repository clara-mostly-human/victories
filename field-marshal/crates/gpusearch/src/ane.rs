//! The network's part of some batches on the Neural Engine, the GPU before and after it (`ane.m`).

use super::*;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

extern "C" {
    fn gm_ane(g: *mut c_void, paths: *const *const c_char, views: *const i32, sizes: i32, n_in: i32, out: i32, places: i32, threads: i32, spin: f64) -> *mut c_void;
    fn gm_ane_row(a: *mut c_void, side: i32) -> i32;
    fn gm_ane_did(a: *mut c_void, seconds: *mut f64) -> i32;
    fn gm_go_ane(g: *mut c_void, a: *mut c_void, c: *const Cmd, before: i32, n: i32, place: i32, views: i32) -> i32;
}

/// A map's network as Core ML models, and which batches go there.
pub struct Engine {
    a: *mut c_void,
    /// all three layers there, or the last two
    whole: bool,
    /// of `share.1` batches in turn the first `share.0` go there
    share: (u32, u32),
    turn: AtomicU32,
}

/// How a map's network goes to the Neural Engine.
#[derive(Clone, Copy, Debug)]
pub struct EngineHow<'a> {
    /// compiled models at `path`.vN.mlmodelc, N views each, the smallest first
    pub path: &'a str,
    pub views: &'a [usize],
    pub whole: bool,
    pub threads: usize,
    /// seconds a thread looks for the GPU's word without letting go of its core
    pub spin: f64,
}

impl Metal {
    /// Sets the Neural Engine up for map `map`. No batch goes there before `engine_share`.
    pub fn engine(&mut self, map: usize, how: &EngineHow) -> Result<(), String> {
        let m = &mut self.maps[map];
        let paths: Vec<CString> = how.views.iter().map(|v| CString::new(format!("{}.v{v}.mlmodelc", how.path)).unwrap()).collect();
        let (paths, views): (Vec<_>, Vec<i32>) = (paths.iter().map(|p| p.as_ptr()).collect(), how.views.iter().map(|v| *v as i32).collect());
        let n_in = if how.whole { victris_engine::pvnet::IN as i32 } else { m.h[0] as i32 };
        let a = unsafe { gm_ane(m.g.0, paths.as_ptr(), views.as_ptr(), views.len() as i32, n_in, OUT as i32, SLOTS as i32, how.threads as i32, how.spin) };
        if a.is_null() {
            return Err("the Neural Engine does not take the network".into());
        }
        if !how.whole && unsafe { gm_ane_row(a, 0) } != m.h[0] as i32 {
            return Err(format!("rows of {} numbers for a layer of {}", unsafe { gm_ane_row(a, 0) }, m.h[0]));
        }
        m.engine = Some(Engine { a, whole: how.whole, share: (0, 1), turn: AtomicU32::new(0) });
        Ok(())
    }
    /// Of `of` batches in turn the first `first` go to the Neural Engine from now on.
    pub fn engine_share(&mut self, first: u32, of: u32) {
        if let Some(e) = &mut self.maps[self.now].engine {
            (e.share, e.turn) = ((first, of.max(1)), AtomicU32::new(0));
        }
    }
    /// Batches the Neural Engine did since the last call, and the seconds in Core ML for them all.
    pub fn engine_did(&self) -> (usize, f64) {
        let mut s = 0.0;
        let n = self.maps[self.now].engine.as_ref().map_or(0, |e| unsafe { gm_ane_did(e.a, &mut s) });
        (n as usize, s)
    }
    pub(super) fn engine_next(&self) -> bool {
        self.maps[self.now].engine.as_ref().is_some_and(|e| e.turn.fetch_add(1, Relaxed) % e.share.1 < e.share.0)
    }
    /// A batch with its network on the Neural Engine; false when it does not take it.
    pub(super) fn start_engine(&mut self, slot: usize, n: usize) -> bool {
        let all = self.steps(slot, n);
        let m = &self.maps[self.now];
        let e = m.engine.as_ref().unwrap();
        let views = 2 * n.max(1) as u32;
        let own = |kernel: usize, groups: [u32; 3], threads: [u32; 3]| Cmd { kernel: (KERNEL.len() + kernel) as i32, groups, threads, value: all[0].value };
        let widen = own(1, [OUT as u32 / 8, views.div_ceil(4), 1], [8, 4, 1]);
        let c = if e.whole { vec![all[0], own(0, [views.div_ceil(32), 1, 1], [32, 1, 1]), widen, all[5]] } else { vec![all[0], all[1], all[2], widen, all[5]] };
        unsafe { gm_go_ane(m.g.0, e.a, c.as_ptr(), c.len() as i32 - 2, c.len() as i32, slot as i32, views as i32) == 1 }
    }
}
