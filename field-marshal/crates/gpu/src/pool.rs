//! One GPU shared by many solver threads. A thread hands over a position and both turn lists
//! (`Pool::pairs`) and waits; the pool's own thread gathers what every waiting thread has
//! handed over into one batch, has the GPU play every pair of every position, and hands each
//! thread its answers. Two batches can be on the GPU at once, so a table that comes in while
//! one batch runs starts at once in the other. The deciding stays with the solver threads:
//! the pool only plays ticks.
//!
//! A trip to the GPU takes about 0.2 ms on an M4 however small the table (most of it Metal's
//! own start-up of a batch; polling instead of sleeping does not shorten it), so a thread that
//! waits alone is held up: give the solver more threads than cores.

use crate::*;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

/// Batches on the GPU at once (slots 0 and 1 of the GPU's buffers).
const DEPTH: usize = 2;

struct Answer {
    ready: AtomicBool,
    out: Mutex<Vec<GOut>>,
}

struct Job {
    answer: Arc<Answer>,
    g: GState,
    fl: [GFlight; GP],
    meta: u32,
    x: usize,
    ours: Vec<u32>,
    theirs: Vec<u32>,
}

#[derive(Default, Clone, Debug)]
pub struct PoolStats {
    pub batches: u64,
    pub jobs: u64,
    pub pairs: u64,
    pub gpu_ms: f64,
    pub flagged: u64,
}

struct Shared {
    pending: VecDeque<Job>,
    next: u64,
    /// engines waiting to have their tables sent, and the worlds known by key
    world_req: Vec<(u64, Engine)>,
    world_done: HashMap<u64, Result<u32, String>>,
    worlds: HashMap<String, u32>,
    stats: PoolStats,
}

struct Sync {
    m: Mutex<Shared>,
    /// the pool's thread sleeps on this for work
    work: Condvar,
    /// solver threads sleep on this for answers
    answers: Condvar,
    /// tables and world requests waiting (read without the lock)
    waiting: AtomicUsize,
    stop: AtomicBool,
}

pub struct Pool {
    sh: Arc<Sync>,
    thread: Option<std::thread::JoinHandle<()>>,
    pub name: String,
}

impl Pool {
    /// Opens the GPU and starts the pool's thread. `max_pairs`: the most pairs in one batch.
    pub fn start(tg: u32, max_pairs: usize) -> Result<Pool, String> {
        let gpu = Gpu::open(tg)?;
        let name = gpu.name.clone();
        let sh = Arc::new(Sync {
            m: Mutex::new(Shared { pending: VecDeque::new(), next: 1, world_req: Vec::new(), world_done: HashMap::new(), worlds: HashMap::new(), stats: PoolStats::default() }),
            work: Condvar::new(),
            answers: Condvar::new(),
            waiting: AtomicUsize::new(0),
            stop: AtomicBool::new(false),
        });
        let sh2 = sh.clone();
        let thread = std::thread::Builder::new().name("gpu-pool".into()).spawn(move || run(gpu, sh2, max_pairs.max(1024))).map_err(|e| e.to_string())?;
        Ok(Pool { sh, thread: Some(thread), name })
    }

    /// The world number of this engine's map and rules (sent to the GPU the first time).
    pub fn world(&self, e: &Engine) -> Result<u32, String> {
        let key = format!("{}|{}|{}", e.rules.hash, e.map.name, e.rules.legacy_pickups);
        let sh = &*self.sh;
        let mut st = sh.m.lock().unwrap();
        if let Some(w) = st.worlds.get(&key) {
            return Ok(*w);
        }
        let t = st.next;
        st.next += 1;
        st.world_req.push((t, e.clone()));
        sh.waiting.fetch_add(1, Ordering::SeqCst);
        sh.work.notify_one();
        loop {
            if let Some(r) = st.world_done.remove(&t) {
                if let Ok(w) = r {
                    st.worlds.insert(key, w);
                }
                return r;
            }
            st = sh.answers.wait(st).unwrap();
        }
    }

    /// Every pair of `ours` (seat `x`) against `theirs` played from `s`, row by row (ours[a]
    /// against theirs[b] is `out[a * theirs.len() + b]`), with the fingerprint `r` ticks deep.
    /// False when the position or a turn does not fit the GPU: then nothing is played. A pair
    /// with `flags != 0` in `out` was not played either and is the caller's to play.
    pub fn pairs(&self, e: &Engine, world: u32, s: &State, x: usize, r: u32, ours: &[RawTurn], theirs: &[RawTurn], out: &mut Vec<GOut>) -> bool {
        let mut g = GState::default();
        let mut fl = [GFlight::default(); GP];
        if !pack(e, s, &mut g, &mut fl) {
            return false;
        }
        let mut po = Vec::with_capacity(ours.len());
        for t in ours {
            match t.pack() {
                Some(v) => po.push(v),
                None => return false,
            }
        }
        let mut pt = Vec::with_capacity(theirs.len());
        for t in theirs {
            match t.pack() {
                Some(v) => pt.push(v),
                None => return false,
            }
        }
        let answer = Arc::new(Answer { ready: AtomicBool::new(false), out: Mutex::new(Vec::new()) });
        let sh = &*self.sh;
        {
            let mut st = sh.m.lock().unwrap();
            st.pending.push_back(Job { answer: answer.clone(), g, fl, meta: meta(r, x, world), x, ours: po, theirs: pt });
            sh.waiting.fetch_add(1, Ordering::SeqCst);
        }
        sh.work.notify_one();
        {
            let mut st = sh.m.lock().unwrap();
            while !answer.ready.load(Ordering::Acquire) {
                st = sh.answers.wait(st).unwrap();
            }
        }
        *out = std::mem::take(&mut *answer.out.lock().unwrap());
        true
    }

    pub fn stats(&self) -> PoolStats {
        self.sh.m.lock().unwrap().stats.clone()
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        self.sh.stop.store(true, Ordering::SeqCst);
        {
            let _st = self.sh.m.lock().unwrap();
            self.sh.work.notify_all();
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// A batch on the GPU: its slot and (answer, first output, pairs) of each job.
type Flight = (usize, Vec<(Arc<Answer>, usize, usize)>);

/// The pool's thread: start a batch whenever tables wait and a slot is free, else hand back
/// the oldest batch on the GPU (waiting for it), else sleep until a table comes.
fn run(mut gpu: Gpu, sh: Arc<Sync>, max_pairs: usize) {
    let mut inflight: VecDeque<Flight> = VecDeque::new();
    let mut free: Vec<usize> = (0..DEPTH).rev().collect();
    loop {
        if !free.is_empty() && sh.waiting.load(Ordering::SeqCst) > 0 {
            let (jobs, worlds) = {
                let mut st = sh.m.lock().unwrap();
                // world tables only while the GPU is idle (they change shared buffers)
                let worlds = if inflight.is_empty() { std::mem::take(&mut st.world_req) } else { Vec::new() };
                // the oldest tables first, up to the batch's size
                let (mut k, mut n) = (0usize, 0usize);
                while k < st.pending.len() {
                    let np = st.pending[k].ours.len() * st.pending[k].theirs.len();
                    if k > 0 && n + np > max_pairs {
                        break;
                    }
                    n += np;
                    k += 1;
                }
                let jobs: Vec<Job> = st.pending.drain(..k).collect();
                sh.waiting.fetch_sub(jobs.len() + worlds.len(), Ordering::SeqCst);
                (jobs, worlds)
            };
            if !worlds.is_empty() {
                let answered: Vec<(u64, Result<u32, String>)> = worlds.into_iter().map(|(t, e)| (t, gpu.world(&e))).collect();
                let mut st = sh.m.lock().unwrap();
                for (t, r) in answered {
                    st.world_done.insert(t, r);
                }
                sh.answers.notify_all();
            }
            if !jobs.is_empty() {
                let slot = free.pop().unwrap();
                inflight.push_back(start(&mut gpu, slot, jobs));
                continue;
            }
        }
        // the oldest batch first (the GPU's queue runs them in order)
        if let Some((s0, index)) = inflight.pop_front() {
            finish(&mut gpu, &sh, s0, index);
            free.push(s0);
            continue;
        }
        if sh.stop.load(Ordering::SeqCst) {
            return;
        }
        let mut st = sh.m.lock().unwrap();
        while sh.waiting.load(Ordering::SeqCst) == 0 && !sh.stop.load(Ordering::SeqCst) {
            st = sh.work.wait(st).unwrap();
        }
    }
}

/// Packs the jobs into the slot's buffers and starts the batch.
fn start(gpu: &mut Gpu, slot: usize, jobs: Vec<Job>) -> Flight {
    let n_pairs: usize = jobs.iter().map(|j| j.ours.len() * j.theirs.len()).sum();
    let mut index = Vec::with_capacity(jobs.len());
    {
        let (states, flights, reqs) = gpu.inputs(slot, jobs.len(), n_pairs);
        let mut q = 0usize;
        for (k, j) in jobs.iter().enumerate() {
            states[k] = j.g;
            flights[k * GP..(k + 1) * GP].copy_from_slice(&j.fl);
            let first = q;
            for &o in &j.ours {
                for &t in &j.theirs {
                    let (t0, t1) = if j.x == 0 { (o, t) } else { (t, o) };
                    reqs[q] = GReq { pos: k as u32, t0, t1, meta: j.meta };
                    q += 1;
                }
            }
            index.push((j.answer.clone(), first, q - first));
        }
    }
    gpu.commit(slot, n_pairs, Mode::Pairs).expect("GPU commit");
    (slot, index)
}

/// Hands each job of an ended batch its answers.
fn finish(gpu: &mut Gpu, sh: &Sync, s0: usize, index: Vec<(Arc<Answer>, usize, usize)>) {
    let ms = gpu.wait(s0).expect("GPU batch");
    let total: usize = index.iter().map(|k| k.2).sum();
    let outs = gpu.outs(s0, total);
    let flagged = outs.iter().filter(|o| o.flags != 0).count() as u64;
    for (a, first, n) in &index {
        *a.out.lock().unwrap() = outs[*first..*first + *n].to_vec();
        a.ready.store(true, Ordering::Release);
    }
    let mut st = sh.m.lock().unwrap();
    st.stats.batches += 1;
    st.stats.jobs += index.len() as u64;
    st.stats.pairs += total as u64;
    st.stats.gpu_ms += ms;
    st.stats.flagged += flagged;
    sh.answers.notify_all();
}
