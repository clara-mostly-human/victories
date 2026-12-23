//! Big networks for the learned search, read on the GPU (`Playbook::tree_pv_gpu_dir`).
//!
//! A network opens on a thread of its own the first time its folder is asked for, so no move
//! waits for it: until it is ready, and on a map the folder has no network for, the bot plays
//! as it does without the setting. A search that gives up on the GPU (`Seat::stalled`) puts it
//! aside for 2 seconds; after `GIVE_UP` such times close together, for 10 minutes.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_gpunet::GpuNet;

/// Cores this process's searches on the GPU may use now, never more than
/// `Playbook::tree_pv_gpu_threads`. Whoever shares the machine's cores out among our bots sets
/// it, from any thread, before a move or during one: a search goes down to it within a few
/// microseconds and up to it within 2 ms. Unless it is set, it holds nothing back.
pub static CORES: AtomicUsize = AtomicUsize::new(usize::MAX);

/// Batches a reader has room for: enough for 1,024 lines under way in batches of an eighth.
const SLOTS: usize = 10;
/// How long the GPU is left alone after a search gave up on it: about 4 moves, on the CPU.
const REST: Duration = Duration::from_secs(2);
/// How long after `GIVE_UP` such times, each within this long of the one before.
const LONG_REST: Duration = Duration::from_secs(600);
/// How long a search waits for the batches the one before it left out (0.3 to 0.5 ms each).
const LANDING: Duration = Duration::from_millis(10);
/// Give-ups after which it gets the long rest.
const GIVE_UP: u32 = 20;

struct Big {
    net: PvNet,
    gpu: GpuNet,
    busy: Mutex<()>,
    rest: Rest,
}

/// How long the GPU is left alone by a kind of search that it did not answer in time.
#[derive(Default)]
pub(crate) struct Rest {
    until: Mutex<Option<Instant>>,
    stalls: AtomicU32,
    last_stall: Mutex<Option<Instant>>,
}

impl Rest {
    pub(crate) fn on(&self) -> bool {
        lock(&self.until).is_some_and(|u| Instant::now() < u)
    }
    /// `what` gave up on the GPU: it is left alone for a while, with `once` only from the second time
    /// in ten minutes on.
    pub(crate) fn stalled(&self, what: &str, once: bool) {
        let now = Instant::now();
        // a bot runs for days: a silence now and then does not add up to a broken GPU
        if lock(&self.last_stall).replace(now).is_none_or(|t| now > t + LONG_REST) {
            self.stalls.store(0, Relaxed);
        }
        let n = self.stalls.fetch_add(1, Relaxed) + 1;
        let long = n % GIVE_UP == 0;
        *lock(&self.until) = if once && n == 1 { None } else { Some(now + if long { LONG_REST } else { REST }) };
        victris_gpusearch::rank::say(format!("gpu: no answer in time on {what} ({n} so far){}", if long { "; off for 10 minutes" } else { "" }));
    }
}

type Folder = OnceLock<HashMap<String, Big>>;

/// A big network in use by one search: nobody else's batches go through it meanwhile.
pub struct Seat {
    big: &'static Big,
    _busy: MutexGuard<'static, ()>,
}

impl Seat {
    pub fn net(&self) -> &'static PvNet {
        &self.big.net
    }
    pub fn gpu(&self) -> &'static GpuNet {
        &self.big.gpu
    }
    /// Waits up to `LANDING` for the batches the last search left out; whether they are back.
    pub fn rested(&self) -> bool {
        let asked = Instant::now();
        while !self.big.gpu.rested() {
            if asked.elapsed() > LANDING {
                return false;
            }
            std::thread::sleep(Duration::from_micros(50));
        }
        true
    }
    /// The search gave up on the GPU: it is left alone for a while.
    pub fn stalled(&self) {
        self.big.rest.stalled(&self.big.net.map, false);
    }
}

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The networks of a folder; the first call starts opening them and returns at once.
fn folder(dir: &str) -> &'static Folder {
    static FOLDERS: OnceLock<Mutex<HashMap<String, &'static Folder>>> = OnceLock::new();
    let mut m = lock(FOLDERS.get_or_init(|| Mutex::new(HashMap::new())));
    if let Some(f) = m.get(dir) {
        return f;
    }
    let f: &'static Folder = Box::leak(Box::new(OnceLock::new()));
    m.insert(dir.to_string(), f);
    let dir = dir.to_string();
    std::thread::spawn(move || {
        let _ = f.set(open(&dir));
    });
    f
}

fn open(dir: &str) -> HashMap<String, Big> {
    let mut all = HashMap::new();
    let Ok(files) = std::fs::read_dir(dir) else {
        eprintln!("gpu: no folder {dir}");
        return all;
    };
    for path in files.flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|x| x == "json")) {
        let map = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let t = Instant::now();
        let Some(net) = PvNet::load(&path) else {
            eprintln!("gpu: {} is not a network this release reads", path.display());
            continue;
        };
        if net.map != map {
            eprintln!("gpu: {} was taught on {}", path.display(), net.map);
            continue;
        }
        match GpuNet::open(&net, SLOTS) {
            Ok(gpu) => {
                eprintln!("gpu: {map} ready, {}x{}, {} ms", net.h1, net.h2, t.elapsed().as_millis());
                all.insert(map, Big { net, gpu, busy: Mutex::new(()), rest: Rest::default() });
            }
            Err(why) => eprintln!("gpu: {map} not used: {why}"),
        }
    }
    all
}

/// Starts opening a folder's networks, if that has not begun.
pub fn warm(dir: &str) {
    if !dir.is_empty() {
        folder(dir);
    }
}

/// The big network for `map`, when there is one, it is open, and the GPU is free and well.
/// A search that ended on time left its last batches out: they get up to `LANDING` to finish.
pub fn seat(dir: &str, map: &str) -> Option<Seat> {
    if dir.is_empty() {
        return None;
    }
    let big = folder(dir).get()?.get(map)?;
    let busy = match big.busy.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return None,
    };
    if big.rest.on() {
        return None;
    }
    let seat = Seat { big, _busy: busy };
    seat.rested().then_some(seat)
}

/// Waits until a folder's networks are open (for tests and the offline arena, where the first
/// moves should not be played without them); how many there are.
pub fn wait(dir: &str) -> usize {
    folder(dir).wait_for()
}

trait WaitFor {
    fn wait_for(&self) -> usize;
}
impl WaitFor for Folder {
    fn wait_for(&self) -> usize {
        loop {
            if let Some(m) = self.get() {
                return m.len();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
