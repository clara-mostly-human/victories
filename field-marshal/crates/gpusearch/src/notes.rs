//! For measuring: what happened when in a search, written down while somebody wants to know (`begin`), and read afterwards (`write`). A line of the
//! file: what it was, four numbers, when the core began and ended it, and for some two times more, all in microseconds since the first.
//!   0  a search                      waves out at most, batches out at most
//!   1  a batch goes to the GPU       its place; when the GPU began and ended it
//!   2  the same with the Neural      its place, or -1: only lists of batches before; of how many batches the lists of turns are made with it; when the
//!      Engine (`Chip::early`)        GPU began and ended it
//!   3  a wave goes to the GPU        its place, its steps; when the GPU began and ended it
//!   4  a run of the Neural Engine    the first place of its batch, which run of it, the batch's boards; when its thread took the batch, and when
//!                                    it knew that the GPU was done with the first steps
//!   5  answers are taken in          the batch's place, its positions, `A_VALUES` or `A_LISTS` or both, lines that still wait
//!   6  the halves tell each other
//!   7  the core made a batch         its positions, the core's lines so far, those of them that stopped, lines that wait
//!   8  the core had nothing to do

pub const SEARCH: i32 = 0;
pub const TAKEN: i32 = 5;
pub const TOLD: i32 = 6;
pub const MADE: i32 = 7;
pub const IDLE: i32 = 8;

#[cfg(gpusearch)]
mod there {
    use std::ffi::{c_char, CString};
    extern "C" {
        fn gm_noting() -> f64;
        fn gm_note(what: i32, n: *const i32, from: f64);
        fn gm_notes(path: *const c_char) -> i32;
    }
    pub fn now() -> f64 { unsafe { gm_noting() } }
    pub fn note(what: i32, n: [u32; 4], from: f64) { unsafe { gm_note(what, n.map(|n| n as i32).as_ptr(), from) } }
    pub fn begin() { unsafe { gm_notes(std::ptr::null()) }; }
    pub fn write(path: &str) -> i32 { let p = CString::new(path).unwrap(); unsafe { gm_notes(p.as_ptr()) } }
}
/// Without a GPU: the core's alone.
#[cfg(not(gpusearch))]
mod there {
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::sync::{Mutex, OnceLock};
    use std::time::Instant;
    type Note = (i32, [u32; 4], f64, f64);
    static ON: AtomicBool = AtomicBool::new(false);
    static ALL: Mutex<Vec<Note>> = Mutex::new(Vec::new());
    static FIRST: OnceLock<Instant> = OnceLock::new();
    pub fn now() -> f64 { if ON.load(Relaxed) { 1.0 + FIRST.get_or_init(Instant::now).elapsed().as_secs_f64() } else { 0.0 } }
    pub fn note(what: i32, n: [u32; 4], from: f64) { if ON.load(Relaxed) { ALL.lock().unwrap().push((what, n, from, now())) } }
    pub fn begin() { ON.store(true, Relaxed) }
    pub fn write(path: &str) -> i32 {
        ON.store(false, Relaxed);
        let all = std::mem::take(&mut *ALL.lock().unwrap());
        let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) else { return -1 };
        let us = |t: f64| (t - all[0].2) * 1e6;
        for (what, n, from, to) in &all { let _ = writeln!(f, "{what} {} {} {} {} {:.1} {:.1} 0 0", n[0], n[1], n[2], n[3], us(*from), us(*to)); }
        all.len() as i32
    }
}

/// When it is now, for `note`; 0 while nobody wants to know.
pub(crate) fn now() -> f64 { there::now() }
/// `what` began at `from` and is over now.
pub(crate) fn note(what: i32, n: [u32; 4], from: f64) { if from > 0.0 { there::note(what, n, from) } }
/// From now on, up to 65,536 of them.
pub fn begin() { there::begin() }
/// Nothing may be out. They go to the end of the file `path`, and no more are written down. How many it was; below 0: there is no such file.
pub fn write(path: &str) -> i32 { there::write(path) }
