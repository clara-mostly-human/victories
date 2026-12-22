//! Solves that step aside while the GPU works for them.
//!
//! A solve asks for one last tick at a time, and a trip to the GPU takes as long as a hundred of
//! them. So a thread keeps many solves going, each on a stack of its own (`corosensei`): one that
//! needs a last tick worked out hands it in and steps aside (`Pause::ask`), and the thread goes on
//! with another whose answer has come back. What all the threads hand in is taken in bulk by the
//! feeders: threads that do nothing but pack it for the GPU, send it, and give the answers out.
//! They can be put on the slow cores, so the fast ones only solve.
//!
//! The batches make themselves: while a feeder is away with one, the next one gathers. And no
//! solving thread waits while there is something to do: with nothing to go on with, it takes back
//! what it handed in last and no feeder has fetched yet, and works that out itself.

use corosensei::stack::DefaultStack;
use corosensei::{Coroutine, CoroutineResult, Yielder};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, State};
use victris_gpu::last::{Game, LastGpu, Trips};

/// How the work is split.
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    /// threads that solve, and the most solves each keeps going
    pub solvers: usize,
    pub solves: usize,
    /// threads that feed the GPU, one batch each at a time
    pub feeders: usize,
    /// macOS's class of work for each kind (9 background: the slow cores only; 17 utility;
    /// 21 default; 0: left as it is)
    pub solver_qos: u32,
    pub feeder_qos: u32,
    /// the most games in a batch; a feeder waits up to `wait` for `least` of them
    pub most: usize,
    pub least: usize,
    pub wait: Duration,
    /// bytes of a solve's stack (only what is used takes memory)
    pub stack: usize,
}

/// A last tick handed in. It points into the stack of a solve that stands still until the
/// answer has been written.
struct Ask {
    e: *const Engine,
    s: *const State,
    to: *const Cell<Option<(i32, i32)>>,
    x: u32,
    /// the thread it came from, and which of its solves
    who: u32,
    which: u32,
}
// SAFETY: what it points to is not touched by the solve until its number is in the thread's
// inbox, which the feeder puts there after it has written the answer.
unsafe impl Send for Ask {}

/// Threads wait here for things others put in.
struct Tray<T> {
    m: Mutex<(T, bool)>,
    more: Condvar,
}
impl<T: Default> Tray<T> {
    fn new() -> Tray<T> {
        Tray { m: Mutex::new((T::default(), false)), more: Condvar::new() }
    }
}

/// A solve's way to step aside.
pub struct Pause<'a> {
    y: &'a Yielder<(), ()>,
    out: &'a RefCell<Vec<Ask>>,
    who: u32,
    which: u32,
}

impl Pause<'_> {
    /// The floor and the ceiling of the last tick from `s` for seat `x` (None: the GPU cannot
    /// hold it), and how long the solve stood still. `e` must be kept for as long as the run.
    pub fn ask(&self, e: &'static Engine, s: &State, x: usize) -> (Option<(i32, i32)>, Duration) {
        let to = Cell::new(None);
        let t0 = Instant::now();
        self.out.borrow_mut().push(Ask { e, s, to: &to, x: x as u32, who: self.who, which: self.which });
        self.y.suspend(());
        (to.get(), t0.elapsed())
    }
}

/// What a run came to.
#[derive(Default, Debug)]
pub struct Report {
    pub trips: Trips,
    /// solves going at once, all threads, at the most
    pub solves: u64,
    /// time the solving threads had nothing to go on with, and the feeders nothing to take
    pub idle_ms: f64,
    pub feeders_idle_ms: f64,
    /// last ticks a solving thread took back
    pub taken: u64,
}

/// Puts the calling thread in one of macOS's classes of work.
pub fn class_of_work(class: u32) {
    #[cfg(target_os = "macos")]
    if class > 0 {
        extern "C" {
            fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
        }
        // SAFETY: it only changes how the calling thread is scheduled
        if unsafe { pthread_set_qos_class_self_np(class, 0) } != 0 {
            eprintln!("cannot put a thread in class {class}");
        }
    }
    let _ = class;
}

/// Runs `work` on every solve of the plan. Each call of `work` goes on taking jobs until there
/// are none left; `turns` lists a seat's turns one tick from the end.
pub fn run(p: &Plan, turns: &(dyn Fn(&Engine, &State, usize, &mut Vec<RawTurn>) + Sync), work: &(dyn Fn(&Pause) + Sync)) -> Result<Report, String> {
    let asked: Tray<VecDeque<Ask>> = Tray::new();
    let back: Vec<Tray<Vec<u32>>> = (0..p.solvers).map(|_| Tray::new()).collect();
    let gpus: Vec<LastGpu> = (0..p.feeders.max(1)).map(|_| LastGpu::open()).collect::<Result<_, _>>()?;
    let (solves, idle, feeders_idle, taken) = (AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0));
    let trips = std::thread::scope(|scope| {
        let feeders: Vec<_> = gpus
            .into_iter()
            .map(|mut gpu| {
                let (asked, back, feeders_idle) = (&asked, &back, &feeders_idle);
                scope.spawn(move || {
                    class_of_work(p.feeder_qos);
                    let mut batch: Vec<Ask> = Vec::with_capacity(p.most);
                    let mut out = Vec::new();
                    let mut done: Vec<Vec<u32>> = vec![Vec::new(); p.solvers];
                    loop {
                        batch.clear();
                        {
                            let t0 = Instant::now();
                            let mut q = asked.m.lock().unwrap();
                            while q.0.is_empty() && !q.1 {
                                q = asked.more.wait(q).unwrap();
                            }
                            if q.0.len() < p.least && !q.1 {
                                q = asked.more.wait_timeout_while(q, p.wait, |q| q.0.len() < p.least && !q.1).unwrap().0;
                            }
                            if q.0.is_empty() {
                                if q.1 {
                                    break;
                                }
                                continue;
                            }
                            let n = q.0.len().min(p.most);
                            batch.extend(q.0.drain(..n));
                            if !q.0.is_empty() {
                                asked.more.notify_one();
                            }
                            feeders_idle.fetch_add(t0.elapsed().as_nanos() as u64, Relaxed);
                        }
                        // SAFETY: see `Ask`
                        let games: Vec<Game> = batch.iter().map(|a| unsafe { Game { e: &*a.e, s: &*a.s, x: a.x as usize } }).collect();
                        if let Err(why) = gpu.play(&games, turns, &mut out) {
                            // (the solves then work these out themselves)
                            eprintln!("gpu: {why}");
                            out.clear();
                            out.resize(batch.len(), None);
                        }
                        for (a, o) in batch.iter().zip(&out) {
                            // SAFETY: see `Ask`
                            unsafe { (*a.to).set(*o) };
                            done[a.who as usize].push(a.which);
                        }
                        for (l, t) in done.iter_mut().zip(back) {
                            if !l.is_empty() {
                                t.m.lock().unwrap().0.append(l);
                                t.more.notify_one();
                            }
                        }
                    }
                    gpu.trips
                })
            })
            .collect();
        let solvers: Vec<_> = (0..p.solvers)
            .map(|who| {
                let (asked, back, solves, idle, taken) = (&asked, &back[who], &solves, &idle, &taken);
                scope.spawn(move || {
                    class_of_work(p.solver_qos);
                    let out: RefCell<Vec<Ask>> = RefCell::new(Vec::new());
                    let out = &out;
                    let mut all: Vec<Coroutine<(), (), (), DefaultStack>> = Vec::new();
                    let (mut ready, mut going, mut dry): (VecDeque<u32>, usize, bool) = (VecDeque::new(), 0, false);
                    let send = || {
                        let mut l = out.borrow_mut();
                        if !l.is_empty() {
                            asked.m.lock().unwrap().0.extend(l.drain(..));
                            asked.more.notify_one();
                        }
                    };
                    loop {
                        if ready.is_empty() {
                            send();
                            let mut q = back.m.lock().unwrap();
                            if q.0.is_empty() && (dry || all.len() >= p.solves) {
                                if going == 0 {
                                    break;
                                }
                                drop(q);
                                let mine = {
                                    let mut a = asked.m.lock().unwrap();
                                    let at = a.0.iter().rposition(|a| a.who == who as u32);
                                    at.and_then(|i| a.0.remove(i))
                                };
                                if let Some(a) = mine {
                                    // (its answer stays None: the solve works it out)
                                    taken.fetch_add(1, Relaxed);
                                    ready.push_back(a.which);
                                    continue;
                                }
                                q = back.m.lock().unwrap();
                                let t0 = Instant::now();
                                while q.0.is_empty() {
                                    q = back.more.wait(q).unwrap();
                                }
                                idle.fetch_add(t0.elapsed().as_nanos() as u64, Relaxed);
                            }
                            ready.extend(q.0.drain(..));
                        }
                        let which = match ready.pop_front() {
                            Some(i) => i,
                            None => {
                                // every solve waits: one more
                                let which = all.len() as u32;
                                let stack = DefaultStack::new(p.stack).expect("no room for a stack");
                                // SAFETY: the coroutines end, or are dropped, before what
                                // they borrow does: all of it outlives this loop
                                all.push(unsafe { Coroutine::with_stack_unchecked(stack, move |y: &Yielder<(), ()>, ()| work(&Pause { y, out, who: who as u32, which })) });
                                going += 1;
                                solves.fetch_add(1, Relaxed);
                                which
                            }
                        };
                        // (a solve that panics would take its stack away under the feeders)
                        let run = std::panic::AssertUnwindSafe(|| all[which as usize].resume(()));
                        let Ok(run) = std::panic::catch_unwind(run) else { std::process::abort() };
                        if let CoroutineResult::Return(()) = run {
                            going -= 1;
                            dry = true;
                        }
                        if out.borrow().len() >= 64 {
                            send();
                        }
                    }
                })
            })
            .collect();
        for s in solvers {
            s.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
        }
        asked.m.lock().unwrap().1 = true;
        asked.more.notify_all();
        let mut sum = Trips::default();
        for f in feeders {
            let t = f.join().unwrap_or_else(|e| std::panic::resume_unwind(e));
            sum.trips += t.trips;
            sum.games += t.games;
            sum.pairs += t.pairs;
            sum.turns += t.turns;
            sum.back += t.back;
            sum.gpu_ms += t.gpu_ms;
            sum.pack_ms += t.pack_ms;
            sum.sides += t.sides;
            sum.sides_ms += t.sides_ms;
            sum.wait_ms += t.wait_ms;
        }
        sum
    });
    Ok(Report { trips, solves: solves.into_inner(), idle_ms: idle.into_inner() as f64 / 1e6, feeders_idle_ms: feeders_idle.into_inner() as f64 / 1e6, taken: taken.into_inner() })
}
