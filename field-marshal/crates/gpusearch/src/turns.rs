//! Who of several searches is on the clock, for searches in processes of their own that share one GPU.
//!
//! The GPU takes batches in the order they are handed over, so a search gets as much of it as it has lines waiting
//! there, whatever hangs on its move: one that only fills the wait for its next tick takes as much as one whose time
//! is running. So each search says when its time begins and until when (`on_clock`), with a number for how much hangs
//! on the move, in a small file that all of them have in memory, and looks there with every batch whether it is one that holds back
//! (`Sharing`). There is no process in the middle: an entry counts until the time it names and no
//! longer, so a bot that dies or hangs is out of the way within its move.

use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// Searches the file has room for.
const SEATS: usize = 32;
/// No move takes longer: an entry that names a later time is a left-over (the machine's clock starts again with it).
const LONGEST: Duration = Duration::from_secs(2);

/// (a line of the processor's memory each, so that they don't take it from each other)
#[repr(C, align(128))]
#[derive(Debug)]
struct Entry {
    /// the process that has it, 0 none
    who: AtomicU32,
    /// microseconds of the machine's clock until which its search is on the clock, times 65,536, and how much hangs on its move
    word: AtomicU64,
}

#[derive(Debug)]
pub struct Turns {
    all: &'static [Entry; SEATS],
    /// its own entry; none was left: it holds back for the others, and they don't for it
    mine: Option<usize>,
}

/// Microseconds since the machine started, the same in every process.
fn clock() -> u64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    t.tv_sec as u64 * 1_000_000 + t.tv_nsec as u64 / 1000
}

impl Turns {
    /// The file is made where there is none.
    pub fn open(path: &Path) -> io::Result<Turns> {
        use std::os::fd::AsRawFd;
        let file = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path)?;
        let size = std::mem::size_of::<[Entry; SEATS]>();
        if file.metadata()?.len() < size as u64 {
            file.set_len(size as u64)?;
        }
        let at = unsafe { libc::mmap(std::ptr::null_mut(), size, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, file.as_raw_fd(), 0) };
        if at == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        // (for as long as the process lives; every bit pattern is an entry)
        let all = unsafe { &*(at as *const [Entry; SEATS]) };
        let me = std::process::id();
        let mine = all.iter().position(|e| {
            let who = e.who.load(Relaxed);
            let gone = who == 0 || (unsafe { libc::kill(who as i32, 0) } != 0 && io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH));
            gone && e.who.compare_exchange(who, me, Relaxed, Relaxed).is_ok()
        });
        let turns = Turns { all, mine };
        turns.off();
        Ok(turns)
    }

    /// Our time runs until `until`; `weight`: how much hangs on the move.
    pub fn on_clock(&self, weight: u16, until: Instant) {
        if let Some(i) = self.mine {
            let left = until.saturating_duration_since(Instant::now()).min(LONGEST / 2);
            self.all[i].word.store((clock() + left.as_micros() as u64) << 16 | weight as u64, Relaxed);
        }
    }
    /// Our move is made.
    pub fn off(&self) {
        if let Some(i) = self.mine {
            self.all[i].word.store(0, Relaxed);
        }
    }
    /// The most that hangs on the move of any other search that is on the clock now; None: there is none.
    pub fn others(&self) -> Option<u16> {
        let now = clock();
        let on = |word: u64| (word >> 16) > now && (word >> 16) - now <= LONGEST.as_micros() as u64;
        self.all.iter().enumerate().filter(|(i, _)| Some(*i) != self.mine).map(|(_, e)| e.word.load(Relaxed)).filter(|w| on(*w)).map(|w| w as u16).max()
    }
}

impl Drop for Turns {
    fn drop(&mut self) {
        self.off();
        if let Some(i) = self.mine {
            self.all[i].who.store(0, Relaxed);
        }
    }
}

/// How a search holds back for others (`Flow::sharing`).
#[derive(Clone, Copy, Debug)]
pub struct Sharing {
    pub turns: &'static Turns,
    /// how much hangs on our move; None: we only wait for the next tick
    pub weight: Option<u16>,
    /// Batches out and lines waiting (`Flow::run`, `under_way`) while we wait and somebody is on the clock,
    pub waiting: (u32, u32),
    /// and while we are on the clock ourselves and so much more (`by`) hangs on somebody else's move.
    pub less: (u32, u32),
    pub by: u16,
}

impl Sharing {
    /// Batches out and lines waiting that we keep to now; None: as many as we like.
    pub fn now(&self) -> Option<(u32, u32)> {
        let others = self.turns.others()?;
        match self.weight {
            None => Some(self.waiting),
            Some(ours) if others >= ours.saturating_add(self.by) => Some(self.less),
            Some(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("victris-turns-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&p);
        p
    }

    #[test]
    fn an_entry_counts_for_the_others_until_its_time() {
        let path = file("time");
        let (a, b) = (Turns::open(&path).unwrap(), Turns::open(&path).unwrap());
        assert_ne!(a.mine, b.mine);
        assert_eq!((a.others(), b.others()), (None, None));
        a.on_clock(70, Instant::now() + Duration::from_millis(60));
        assert_eq!((a.others(), b.others()), (None, Some(70)));
        // (a search that hangs or dies takes nothing back)
        std::thread::sleep(Duration::from_millis(70));
        assert_eq!(b.others(), None);
        a.on_clock(70, Instant::now() + Duration::from_secs(60));
        assert_eq!(b.others(), Some(70));
        a.off();
        assert_eq!(b.others(), None);
        // (a left-over from before the machine started again)
        a.all[a.mine.unwrap()].word.store((clock() + 10_000_000) << 16 | 5, Relaxed);
        assert_eq!(b.others(), None);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn seats_of_the_dead_are_taken_again() {
        let path = file("dead");
        let first = Turns::open(&path).unwrap();
        let mut gone = std::process::Command::new("true").spawn().unwrap();
        gone.wait().unwrap();
        for e in first.all.iter().skip(1) {
            e.who.store(gone.id(), Relaxed);
        }
        let others: Vec<_> = (1..SEATS).map(|_| Turns::open(&path).unwrap()).collect();
        assert!(others.iter().all(|t| t.mine.is_some()));
        let none = Turns::open(&path).unwrap();
        assert!(none.mine.is_none());
        none.on_clock(9, Instant::now() + Duration::from_millis(500));
        assert_eq!(first.others(), None);
        first.on_clock(3, Instant::now() + Duration::from_millis(500));
        assert_eq!(none.others(), Some(3));
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn who_waits_holds_back_and_who_has_less_at_stake() {
        let path = file("rule");
        let (a, b): (&'static Turns, Turns) = (Box::leak(Box::new(Turns::open(&path).unwrap())), Turns::open(&path).unwrap());
        let s = |weight| Sharing { turns: a, weight, waiting: (1, 512), less: (2, 1024), by: 40 };
        assert_eq!([None, Some(0), Some(150)].map(|w| s(w).now()), [None; 3]);
        b.on_clock(100, Instant::now() + Duration::from_millis(500));
        assert_eq!([None, Some(0), Some(60), Some(61), Some(150)].map(|w| s(w).now()), [Some((1, 512)), Some((2, 1024)), Some((2, 1024)), None, None]);
        let _ = std::fs::remove_file(path);
    }
}
