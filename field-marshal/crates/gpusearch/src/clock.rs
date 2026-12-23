//! The time that a search goes by: the machine's. In a test a thread can have one of its own that moves by what is done and not by how busy the machine is
//! (`by_count`), so that the same search comes out the same every time, also beside eight others on a loaded computer.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

static ANY: AtomicBool = AtomicBool::new(false);
thread_local! {
    /// this thread's time, and how much every look at it takes
    static OWN: Cell<Option<(Instant, Duration)>> = const { Cell::new(None) };
}

#[inline]
pub fn now() -> Instant {
    if !ANY.load(Relaxed) { return Instant::now(); }
    OWN.with(|c| match c.get() {
        Some((t, step)) => {
            c.set(Some((t + step, step)));
            t + step
        }
        None => Instant::now(),
    })
}
pub fn since(t: Instant) -> f64 { now().saturating_duration_since(t).as_secs_f64() }

/// From now on this thread's time stands still but for `step` with every look at it (a search looks once every few lines) and what `pass` adds.
pub fn by_count(step: Duration) {
    ANY.store(true, Relaxed);
    OWN.set(Some((Instant::now(), step)));
}
/// So many seconds go by in which this thread waits.
pub fn pass(seconds: f64) {
    match OWN.get() {
        Some((t, step)) => OWN.set(Some((t + Duration::from_secs_f64(seconds), step))),
        None => std::thread::sleep(Duration::from_secs_f64(seconds)),
    }
}

/// Seconds that this thread has been on a processor: less than the time that went by where others took the core.
pub fn cpu() -> f64 {
    #[repr(C)]
    struct Time { whole: i64, nano: i64 }
    extern "C" { fn clock_gettime(which: i32, t: *mut Time) -> i32; }
    let mut t = Time { whole: 0, nano: 0 };
    // (`CLOCK_THREAD_CPUTIME_ID`)
    unsafe { clock_gettime(if cfg!(target_os = "macos") { 16 } else { 3 }, &mut t) };
    t.whole as f64 + t.nano as f64 * 1e-9
}
