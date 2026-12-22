//! Lists of turns made beside the thread that leads the work.
//!
//! What a side can do takes the CPU far longer to list than all else it does for a position, and
//! nothing waits for it but that position: the leading thread asks for the lists of positions it
//! is about to open, and opens each when its lists are there.

use super::*;
use std::sync::{Condvar, Mutex};

pub(super) type Key = (u32, u64);
pub(super) struct Job {
    pub key: Key,
    pub e: &'static Engine,
    pub s: State,
    pub seat: usize,
    pub r: u32,
    /// the shots of a group
    pub most: usize,
}
pub(super) struct Made {
    pub key: Key,
    pub e: &'static Engine,
    pub turns: Vec<RawTurn>,
    pub info: Option<deep::Info>,
}

pub(super) fn make(h: &Hooks, e: &Engine, s: &State, seat: usize, r: u32, most: usize, turns: &mut Vec<RawTurn>) -> Option<deep::Info> {
    (h.turns)(e, s, seat, r, turns);
    (r > 2).then(|| deep::Info::of(e, s, seat, turns, most))
}
fn run(h: &Hooks, j: Job) -> Made {
    let mut turns = Vec::new();
    let info = make(h, j.e, &j.s, j.seat, j.r, j.most, &mut turns);
    Made { key: j.key, e: j.e, turns, info }
}

#[derive(Default)]
struct Pile {
    todo: VecDeque<Job>,
    done: Vec<Made>,
    /// being made
    doing: usize,
    end: bool,
    busy_ms: f64,
}
#[derive(Default)]
pub(super) struct Desk {
    pile: Mutex<Pile>,
    /// there is work; there is a list
    work: Condvar,
    list: Condvar,
}
impl Desk {
    pub(super) fn ask(&self, l: Vec<Job>) {
        if !l.is_empty() {
            self.pile.lock().unwrap().todo.extend(l);
            self.work.notify_all();
        }
    }
    pub(super) fn take(&self) -> Vec<Made> {
        std::mem::take(&mut self.pile.lock().unwrap().done)
    }
    /// For a thread with nothing else to do: it makes one of the lists itself, or waits for one.
    pub(super) fn help(&self, h: &Hooks) {
        let mut p = self.pile.lock().unwrap();
        if let Some(j) = p.todo.pop_front() {
            drop(p);
            let m = run(h, j);
            self.pile.lock().unwrap().done.push(m);
            return;
        }
        while p.done.is_empty() && p.doing > 0 {
            p = self.list.wait(p).unwrap();
        }
    }
    /// A helper's work, until the end.
    pub(super) fn serve(&self, h: &Hooks) {
        let mut p = self.pile.lock().unwrap();
        loop {
            if p.end {
                return;
            }
            let Some(j) = p.todo.pop_front() else {
                p = self.work.wait(p).unwrap();
                continue;
            };
            p.doing += 1;
            drop(p);
            let t0 = Instant::now();
            let m = run(h, j);
            p = self.pile.lock().unwrap();
            p.busy_ms += t0.elapsed().as_secs_f64() * 1e3;
            p.doing -= 1;
            p.done.push(m);
            self.list.notify_one();
        }
    }
    pub(super) fn busy_ms(&self) -> f64 {
        self.pile.lock().unwrap().busy_ms
    }
}
/// Sends the helpers home, also when the leading thread stops on an error.
pub(super) struct Shut<'a>(pub &'a Desk);
impl Drop for Shut<'_> {
    fn drop(&mut self) {
        self.0.pile.lock().unwrap_or_else(|e| e.into_inner()).end = true;
        self.0.work.notify_all();
    }
}
