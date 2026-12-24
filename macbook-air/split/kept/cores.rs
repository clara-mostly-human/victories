//! How many processor cores a search on the GPU takes now (`Playbook::tree_pv_cores_file`).
//!
//! Every bot of ours in a match holds a lock on one byte of a common file, the byte numbered by
//! its process id. Counting the locks says how many of us are playing. The system lets go of a
//! lock when its process ends, however it ends, so a bot that dies is not counted. Nothing is
//! ever written to the file, and nobody waits for anybody.

use std::collections::HashMap;
use std::fs::File;
use std::os::fd::AsRawFd;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// The files opened so far and whether our lock is on them. They stay open: closing one would
/// let go of the lock.
fn files() -> MutexGuard<'static, HashMap<String, (Option<File>, bool)>> {
    static FILES: OnceLock<Mutex<HashMap<String, (Option<File>, bool)>>> = OnceLock::new();
    FILES.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

fn span(kind: i16, start: i64, len: i64) -> libc::flock {
    let mut l: libc::flock = unsafe { std::mem::zeroed() };
    (l.l_type, l.l_whence, l.l_start, l.l_len) = (kind as _, libc::SEEK_SET as _, start, len);
    l
}

/// This process is in a match (again at every move: only the first time does anything).
/// Returns how many processes are, this one included; None when the file cannot be used.
pub fn playing(path: &str) -> Option<u32> {
    let mut all = files();
    let (file, held) = all.entry(path.to_string()).or_insert_with(|| {
        let f = File::options().read(true).write(true).create(true).truncate(false).open(path);
        if let Err(e) = &f {
            eprintln!("cores: {path}: {e}; one core a search");
        }
        (f.ok(), false)
    });
    let fd = file.as_ref()?.as_raw_fd();
    if !*held {
        *held = unsafe { libc::fcntl(fd, libc::F_SETLK, &span(libc::F_WRLCK as i16, std::process::id() as i64, 1)) } == 0;
        if !*held {
            return None;
        }
    }
    // each question names the first lock of another process from `at` on
    let (mut n, mut at) = (1, 0i64);
    while n < 64 {
        let mut l = span(libc::F_WRLCK as i16, at, 0);
        if unsafe { libc::fcntl(fd, libc::F_GETLK, &mut l) } != 0 {
            return None;
        }
        if l.l_type as i32 == libc::F_UNLCK as i32 || l.l_len <= 0 {
            break;
        }
        n += 1;
        at = l.l_start + l.l_len;
    }
    Some(n)
}

/// The match is over: this process is not counted until its next move.
pub fn left() {
    for (file, held) in files().values_mut() {
        if let (Some(f), true) = (file, *held) {
            unsafe { libc::fcntl(f.as_raw_fd(), libc::F_SETLK, &span(libc::F_UNLCK as i16, std::process::id() as i64, 1)) };
            *held = false;
        }
    }
}

/// Cores for a search on the GPU that starts now: `most` without a file; with one, an even
/// share of `total` among the bots playing, from 1 to `most`; 1 when the file cannot be used.
pub fn now(path: &str, total: u32, most: u32) -> usize {
    let most = most.max(1);
    if path.is_empty() || most == 1 {
        return most as usize;
    }
    playing(path).map_or(1, |n| (total / n.max(1)).clamp(1, most)) as usize
}
