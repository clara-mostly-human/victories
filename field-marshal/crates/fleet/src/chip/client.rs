//! The bot's side of the router (`super`): says what the bot sees, and passes its part of the chip on to its search.
//!
//! Nothing here can hold a move up. The deciding thread only writes one line to a socket that
//! never blocks and goes on; answers are taken in by a thread of their own, which calls `set`.
//! The bot has the whole chip (`Part::WHOLE`: it hands over all it can) from the first moment, whenever there is no router,
//! and again as soon as the router is gone, an answer's time is up, or the next move begins.

use super::{Need, Part};
use serde_json::{json, Value};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long after losing the router (or finding none) the bot looks for it again.
const RETRY: Duration = Duration::from_secs(1);

struct Link {
    bot: String,
    path: PathBuf,
    /// tells the search what it may use; called from both threads
    set: Box<dyn Fn(Part) + Send + Sync>,
    /// where the deciding thread writes; none while there is no router
    out: Mutex<Option<UnixStream>>,
    /// the number of what was asked last: answers to anything older are dropped
    n: AtomicU64,
    /// the match, repeated to a router we have only just found
    game: Mutex<Option<Value>>,
    meter: Mutex<Meter>,
    asked: AtomicU32,
    lost: AtomicU32,
    stop: AtomicBool,
}

/// What the bot had in the match so far, over the time it was on the clock.
struct Meter {
    since: Instant,
    thinking: bool,
    gpu: f64,
    think_us: u64,
    gpu_us: f64,
    /// time on the clock with less than a quarter of the GPU, with up to a half, with more
    with: [u64; 3],
    /// `think_us` and `gpu_us` as they were when the last move began
    before: (u64, f64),
}

impl Meter {
    fn new() -> Meter {
        Meter { since: Instant::now(), thinking: false, gpu: 1.0, think_us: 0, gpu_us: 0.0, with: [0; 3], before: (0, 0.0) }
    }
    fn count(&mut self) {
        let us = self.since.elapsed().as_micros() as u64;
        self.since = Instant::now();
        if self.thinking {
            self.think_us += us;
            self.gpu_us += us as f64 * self.gpu;
            self.with[if self.gpu < 0.25 { 0 } else if self.gpu <= 0.5 { 1 } else { 2 }] += us;
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Link {
    fn give(&self, part: Part) {
        (self.set)(part);
        // (a count missed because the other thread is counting is not worth waiting for)
        if let Ok(mut m) = self.meter.try_lock() {
            m.count();
            m.gpu = part.gpu;
        }
    }

    /// One line to the router, or nothing: a socket that cannot take it at once is given up.
    fn say(&self, v: &Value) -> bool {
        let Ok(mut out) = self.out.try_lock() else { return false };
        let Some(s) = out.as_mut() else { return false };
        let line = format!("{v}\n");
        match s.write(line.as_bytes()) {
            Ok(k) if k == line.len() => true,
            _ => {
                let _ = s.shutdown(std::net::Shutdown::Both);
                *out = None;
                false
            }
        }
    }

    /// The link's own thread: finds the router, takes its answers in, starts again when it is gone.
    fn run(&self) {
        crate::machine::set_thread_class(true);
        while !self.stop.load(SeqCst) {
            if let Ok(s) = UnixStream::connect(&self.path) {
                self.talk(s);
                *lock(&self.out) = None;
                self.give(Part::WHOLE);
                self.lost.fetch_add(1, SeqCst);
            }
            let until = Instant::now() + RETRY;
            while Instant::now() < until && !self.stop.load(SeqCst) {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }

    fn talk(&self, s: UnixStream) {
        let Ok(mut ours) = s.try_clone() else { return };
        // The two handles share one socket, so it is blocking for both or for neither: the
        // reader waits in poll().
        if s.set_nonblocking(true).is_err() {
            return;
        }
        let mut hello = format!("{}\n", json!({ "t": "hi", "bot": self.bot, "pid": std::process::id() }));
        {
            // (held until the deciding thread can write, so a match that begins now is told once
            // or twice, never missed)
            let game = lock(&self.game);
            if let Some(g) = game.as_ref() {
                hello.push_str(&format!("{g}\n"));
            }
            if ours.write(hello.as_bytes()).ok() != Some(hello.len()) {
                return;
            }
            *lock(&self.out) = Some(s);
        }
        let mut text = Vec::new();
        let mut buf = [0u8; 4096];
        // when what was last granted runs out
        let mut ends: Option<Instant> = None;
        while !self.stop.load(SeqCst) {
            let now = Instant::now();
            if ends.is_some_and(|e| now >= e) {
                self.give(Part::WHOLE);
                ends = None;
            }
            let wait = ends.map(|e| e - now).unwrap_or(Duration::from_millis(500)).min(Duration::from_millis(500));
            if !super::serve::readable(&ours, wait) {
                continue;
            }
            match ours.read(&mut buf) {
                Ok(0) => return,
                Ok(k) => text.extend_from_slice(&buf[..k]),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => continue,
                Err(_) => return,
            }
            while let Some(end) = text.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = text.drain(..=end).collect();
                let Ok(v) = serde_json::from_slice::<Value>(&line) else { continue };
                let int = |k: &str| v.get(k).and_then(Value::as_u64);
                let (Some(n), Some(part), Some(ms)) = (int("n"), Part::from_json(&v), int("ms")) else { continue };
                if n != self.n.load(SeqCst) {
                    continue;
                }
                self.give(part);
                ends = Some(Instant::now() + Duration::from_millis(ms.min(10_000)));
                // the move this was for ended meanwhile
                if n != self.n.load(SeqCst) {
                    self.give(Part::WHOLE);
                    ends = None;
                }
            }
            if text.len() > 65_536 {
                return;
            }
        }
    }
}

/// The line to the router. Dropping it leaves the bot with the whole chip.
pub struct Client {
    link: Arc<Link>,
}

impl Client {
    /// Starts looking for the router at `path`. `set` is called with `Part::WHOLE` before this returns, and
    /// from then on whenever what the search may use changes.
    pub fn start(path: PathBuf, bot: &str, set: Box<dyn Fn(Part) + Send + Sync>) -> Client {
        let link = Arc::new(Link {
            bot: bot.to_string(),
            path,
            set,
            out: Mutex::new(None),
            n: AtomicU64::new(0),
            game: Mutex::new(None),
            meter: Mutex::new(Meter::new()),
            asked: AtomicU32::new(0),
            lost: AtomicU32::new(0),
            stop: AtomicBool::new(false),
        });
        link.give(Part::WHOLE);
        let l = link.clone();
        // Without the thread nobody ever answers, and the bot keeps the whole chip.
        let _ = std::thread::Builder::new().name("chip".into()).spawn(move || l.run());
        Client { link }
    }

    fn next(&self, thinking: bool) -> u64 {
        let n = self.link.n.fetch_add(1, SeqCst) + 1;
        self.link.give(Part::WHOLE);
        if let Ok(mut m) = self.link.meter.try_lock() {
            m.count();
            m.thinking = thinking;
            if thinking {
                m.before = (m.think_us, m.gpu_us);
            }
        }
        n
    }

    /// A match has begun.
    pub fn game(&self, id: &str, map: &str, opponent: &str) {
        self.next(false);
        let g = json!({ "t": "match", "match": id, "map": map, "opponent": opponent });
        {
            let mut game = lock(&self.link.game);
            self.link.say(&g);
            *game = Some(g);
        }
        *lock(&self.link.meter) = Meter::new();
        self.link.asked.store(0, SeqCst);
        self.link.lost.store(0, SeqCst);
    }

    /// A search begins that can use `most` cores, and `can` of the GPU by itself if that is known.
    pub fn think(&self, most: usize, can: Option<f64>, need: &Need) {
        let n = self.next(true);
        self.link.asked.fetch_add(1, SeqCst);
        let mut v = json!({ "t": "think", "n": n, "most": most.max(1) });
        if let Some(c) = can {
            v["can"] = json!(c);
        }
        need.put(&mut v);
        self.link.say(&v);
    }

    /// The turn is sent after `lines` new lines; the bot searches on until the next one comes, for `ms` at most.
    pub fn ponder(&self, most: usize, ms: u64, lines: Option<u64>) {
        let n = self.next(false);
        let mut v = json!({ "t": "ponder", "n": n, "most": most.max(1), "ms": ms });
        if let Some(l) = lines {
            v["lines"] = json!(l);
        }
        self.link.say(&v);
    }

    /// The bot has nothing to think about until its next move; the one before took `lines` new lines.
    pub fn rest(&self, lines: Option<u64>) {
        let n = self.next(false);
        let mut v = json!({ "t": "rest", "n": n });
        if let Some(l) = lines {
            v["lines"] = json!(l);
        }
        self.link.say(&v);
    }

    /// The match is over. What the router gave us in it, for the match line of the log.
    pub fn over(&self) -> Value {
        self.next(false);
        self.link.say(&json!({ "t": "over" }));
        *lock(&self.link.game) = None;
        let mut m = lock(&self.link.meter);
        m.count();
        let part = |us: u64| (us as f64 / m.think_us.max(1) as f64 * 1000.0).round() / 1000.0;
        json!({
            "gpu": if m.think_us > 0 { json!((m.gpu_us / m.think_us as f64 * 1000.0).round() / 1000.0) } else { Value::Null },
            "time_under_quarter_half_over": [part(m.with[0]), part(m.with[1]), part(m.with[2])],
            "asked": self.link.asked.load(SeqCst),
            "router_lost": self.link.lost.load(SeqCst),
            "router": lock(&self.link.out).is_some(),
        })
    }

    /// Its part of the GPU on average in the move being thought about; none when the bot is not thinking.
    pub fn last_move(&self) -> Option<f64> {
        let mut m = self.link.meter.try_lock().ok().filter(|m| m.thinking)?;
        m.count();
        let (us, gpu_us) = (m.think_us - m.before.0, m.gpu_us - m.before.1);
        (us > 0).then(|| (gpu_us / us as f64 * 1000.0).round() / 1000.0)
    }

    /// Is a router on the line?
    pub fn linked(&self) -> bool {
        lock(&self.link.out).is_some()
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.link.stop.store(true, SeqCst);
        if let Some(s) = lock(&self.link.out).as_ref() {
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
        self.link.give(Part::WHOLE);
    }
}
