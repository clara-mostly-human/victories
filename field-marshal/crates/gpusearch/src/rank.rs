//! Which of a Mac's cores a search takes. The bots run at the highest class an ordinary process may ask for, which has the fast cores (`main`). A search that leaves these
//! to the bots beside it does fewer lines, and theirs stay as they were.

use std::cell::Cell;
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::Instant;

/// How much a search leaves to the others: 0 nothing; 1 it gets a fast core only while none of them wants that one, and is on a slow core otherwise; 2 it is on the slow
/// cores alone.
pub type Leaves = u32;

#[cfg(target_os = "macos")]
fn take(leaves: Leaves) {
    let class = match leaves {
        0 => libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE,
        1 => libc::qos_class_t::QOS_CLASS_UTILITY,
        _ => libc::qos_class_t::QOS_CLASS_BACKGROUND,
    };
    unsafe { libc::pthread_set_qos_class_self_np(class, 0); }
}

/// A thread of its own that does a part of the search has the fast cores as the bot's own thread has (`main`): a new one has a class below that.
pub fn fast() {
    #[cfg(target_os = "macos")]
    take(0);
}

/// While it lives this thread leaves that much to the others.
pub struct Spare(Option<u64>);
/// None, and nothing changes, with 0.
pub fn spare(leaves: Leaves) -> Option<Spare> { spare_until(leaves, None) }
/// The same, but no longer than `until`: a thread that has a slow core only while nobody else wants one may stand still for a second when a program takes them all
/// (Dec 23: a build on the mini, and the turn came 446 ms late). From then on it goes before the others until it is done.
pub fn spare_until(leaves: Leaves, until: Option<Instant>) -> Option<Spare> {
    if leaves == 0 { return None; }
    let s = Spare(until.map(|u| watch().add(u)));
    SPARED.with(|k| k.set(true));
    #[cfg(target_os = "macos")]
    take(leaves);
    Some(s)
}
impl Drop for Spare {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        take(0);
        SPARED.with(|k| k.set(false));
        if let Some(id) = self.0 { watch().end(id); }
    }
}

thread_local! { static SPARED: Cell<bool> = const { Cell::new(false) }; }

/// A line for the log. A thread that leaves its place to others waits for the disk behind them too, so another one writes it.
pub fn say(line: String) {
    if SPARED.with(Cell::get) { watch().say(line) } else { eprintln!("{line}") }
}

/// The searches that have a time to end by, and the thread that sees to it.
struct Watch {
    of: Mutex<Watched>,
    news: Condvar,
}
/// A search: its number, its time, its thread, and what ends its turn before the others once that began.
struct One {
    id: u64,
    until: Instant,
    thread: usize,
    first: Option<usize>,
}
#[derive(Default)]
struct Watched {
    last: u64,
    all: Vec<One>,
    lines: Vec<String>,
    /// when the thread looks again by itself
    next: Option<Instant>,
    /// for tests: how many had to go before the others
    late: u64,
}
fn watch() -> &'static Watch {
    static WATCH: OnceLock<&'static Watch> = OnceLock::new();
    WATCH.get_or_init(|| {
        let w: &'static Watch = Box::leak(Box::new(Watch { of: Mutex::default(), news: Condvar::new() }));
        std::thread::Builder::new().name("search watch".into()).spawn(move || w.go()).expect("a thread");
        w
    })
}
/// How many searches had to go before the others so far.
pub fn late() -> u64 { watch().lock().late }
impl Watch {
    fn lock(&self) -> MutexGuard<'_, Watched> { self.of.lock().unwrap_or_else(|e| e.into_inner()) }
    fn add(&self, until: Instant) -> u64 {
        let mut w = self.lock();
        w.last += 1;
        let id = w.last;
        w.all.push(One { id, until, thread: this_thread(), first: None });
        // (the slices of a wait come by the hundred a second, each with a later time than the one before)
        if w.next.is_none_or(|n| until < n) { self.news.notify_one(); }
        id
    }
    fn end(&self, id: u64) {
        let mut w = self.lock();
        if let Some(k) = w.all.iter().position(|a| a.id == id) {
            if let Some(first) = w.all.swap_remove(k).first { put_back(first); }
        }
    }
    fn say(&self, line: String) {
        self.lock().lines.push(line);
        self.news.notify_one();
    }
    fn go(&self) {
        #[cfg(target_os = "macos")]
        take(0);
        let mut w = self.lock();
        loop {
            let lines = std::mem::take(&mut w.lines);
            if !lines.is_empty() {
                drop(w);
                lines.iter().for_each(|l| eprintln!("{l}"));
                w = self.lock();
                continue;
            }
            let now = Instant::now();
            let mut late = 0;
            // (a thread takes itself off the list before it goes on to anything else, so it is there)
            for a in w.all.iter_mut().filter(|a| a.first.is_none() && a.until <= now) {
                a.first = Some(put_first(a.thread));
                late += 1;
            }
            w.late += late;
            w.next = w.all.iter().filter(|a| a.first.is_none()).map(|a| a.until).min();
            w = match w.next {
                Some(n) => self.news.wait_timeout(w, n.saturating_duration_since(now)).unwrap_or_else(|e| e.into_inner()).0,
                None => self.news.wait(w).unwrap_or_else(|e| e.into_inner()),
            };
        }
    }
}
#[cfg(target_os = "macos")]
extern "C" {
    fn pthread_override_qos_class_start_np(thread: libc::pthread_t, class: libc::qos_class_t, relative: libc::c_int) -> *mut libc::c_void;
    fn pthread_override_qos_class_end_np(over: *mut libc::c_void) -> libc::c_int;
}
#[cfg(target_os = "macos")]
fn this_thread() -> usize { unsafe { libc::pthread_self() as usize } }
#[cfg(target_os = "macos")]
fn put_first(thread: usize) -> usize { unsafe { pthread_override_qos_class_start_np(thread as libc::pthread_t, libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0) as usize } }
#[cfg(target_os = "macos")]
fn put_back(first: usize) {
    if first != 0 { unsafe { pthread_override_qos_class_end_np(first as *mut libc::c_void); } }
}
#[cfg(not(target_os = "macos"))]
fn this_thread() -> usize { 0 }
/// (elsewhere all threads are alike)
#[cfg(not(target_os = "macos"))]
fn put_first(_thread: usize) -> usize { 0 }
#[cfg(not(target_os = "macos"))]
fn put_back(_first: usize) {}

/// The same for the two threads of the Neural Engine's queues that are opened from now on (`nine.m`). They mostly wait for the chip.
pub fn spare_helpers(leaves: Leaves) {
    #[cfg(gpusearch)]
    unsafe {
        extern "C" { fn gm_nine_spare(leaves: u32); }
        gm_nine_spare(leaves);
    }
    #[cfg(not(gpusearch))]
    let _ = leaves;
}
