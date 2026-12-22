//! The router's process (`fleet cores`): one thread that waits on the bots' sockets and answers,
//! one that looks at the world once a second (the settings, the gateway's state, the ratings),
//! and one that writes the log. It opens no connection to the ladder and none to the gateway:
//! what it knows of the gateway it reads from `fleet.db`.

use super::{Grant, Moved, Router, Rules, Say};
use crate::store::{data_dir, default_db, now_ms};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub fn sock_path(root: &Path) -> PathBuf {
    data_dir(root).join("run").join("cores.sock")
}

pub fn log_dir(root: &Path) -> PathBuf {
    data_dir(root).join("cores")
}

/// How long the log is kept, in days.
const KEEP_DAYS: i64 = 7;

/// Waits until `s` has something to read (or is closed), or the time is up.
pub(super) fn readable(s: &UnixStream, wait: Duration) -> bool {
    let mut p = [libc::pollfd { fd: s.as_raw_fd(), events: libc::POLLIN, revents: 0 }];
    // (rounded up: a wait of less than a millisecond must not spin)
    let ms = (wait.as_micros().div_ceil(1000)).min(60_000) as libc::c_int;
    unsafe { libc::poll(p.as_mut_ptr(), 1, ms) > 0 }
}

/// What the router knows from outside its sockets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct World {
    pub rules: Option<Rules>,
    /// bots the gateway has in a match (or may have: see `in_a_match`)
    pub playing: Vec<String>,
    pub ratings: HashMap<String, f64>,
}

/// The gateway's rows older than this say nothing about now.
const FRESH_MS: i64 = 15_000;

/// Which of the `names` (the bots behind the gateway) are in a match, from the gateway's state
/// rows `(bot, ts_ms, detail)`. When the gateway's own row (`*`) is missing or old, nobody knows,
/// and every bot counts as playing: a core too many is kept aside, never one too few.
pub fn in_a_match(names: &[String], rows: &[(String, i64, Value)], now: i64) -> Vec<String> {
    let fresh = |name: &str| rows.iter().find(|r| r.0 == name).filter(|r| now - r.1 <= FRESH_MS);
    if fresh("*").is_none() {
        return names.to_vec();
    }
    names.iter().filter(|n| fresh(n).is_some_and(|r| r.2.get("flow").and_then(|f| f.get("in_match")).and_then(Value::as_bool) == Some(true))).cloned().collect()
}

fn look(root: &Path, last_ratings: &mut Option<Instant>, world: &Mutex<World>) {
    let file: Option<Value> = std::fs::read_to_string(root.join("fleet").join("bots.json")).ok().and_then(|t| serde_json::from_str(&t).ok());
    let names: Vec<String> = file.as_ref().and_then(|f| f.get("bots")).and_then(Value::as_object).map(|b| b.iter().filter(|(_, v)| v.get("gateway").and_then(Value::as_bool) == Some(true)).map(|(k, _)| k.clone()).collect()).unwrap_or_default();
    // Reading only, and never for long: the gateway writes this store.
    let db = rusqlite::Connection::open_with_flags(default_db(root), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX).ok();
    if let Some(d) = &db {
        let _ = d.busy_timeout(Duration::from_millis(500));
    }
    let rows: Vec<(String, i64, Value)> = db.as_ref().map(|d| crate::telemetry::gateway_states(d).into_iter().map(|g| (g.bot, g.ts_ms, g.detail)).collect()).unwrap_or_default();
    let ratings = if last_ratings.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
        *last_ratings = Some(Instant::now());
        db.as_ref().and_then(|d| {
            let mut q = d.prepare("SELECT name, rating FROM ladder WHERE rating IS NOT NULL").ok()?;
            let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?))).ok()?;
            Some(rows.filter_map(|r| r.ok()).collect::<HashMap<_, _>>())
        })
    } else {
        None
    };
    let mut w = world.lock().unwrap_or_else(|p| p.into_inner());
    // A file caught half written, or with a slip in it, changes nothing.
    if let Some(f) = &file {
        w.rules = Some(Rules::from_json(f));
        w.playing = in_a_match(&names, &rows, now_ms());
    }
    if let Some(r) = ratings {
        w.ratings = r;
    }
}

struct Conn {
    stream: UnixStream,
    text: Vec<u8>,
}

/// Sends answers out. A bot that does not take its answers in is let go.
fn send(router: &mut Router, conns: &mut HashMap<u64, Conn>, grants: Vec<Grant>, now: u64) {
    let mut todo = std::collections::VecDeque::from(grants);
    while let Some(g) = todo.pop_front() {
        let Some(c) = conns.get_mut(&g.id) else { continue };
        let line = g.line();
        if c.stream.write(line.as_bytes()).ok() != Some(line.len()) {
            conns.remove(&g.id);
            todo.extend(router.gone(g.id, now));
        }
    }
}

/// The router, until `stop` says so. `world` is looked at every time something happens and at
/// least five times a second; `write` gets every move that is over.
pub fn route(listener: UnixListener, world: Arc<Mutex<World>>, mut write: impl FnMut(Moved, i64), stop: &dyn Fn() -> bool) {
    let _ = listener.set_nonblocking(true);
    let start = Instant::now();
    let clock_ms = now_ms();
    let us = || start.elapsed().as_micros() as u64;
    let mut router = Router::new(Rules::default());
    let mut conns: HashMap<u64, Conn> = HashMap::new();
    let mut next_id = 1u64;
    let mut seen = World::default();
    let mut looked: Option<Instant> = None;
    while !stop() {
        let now = us();
        // five times a second is enough for what changes once a second
        if looked.is_none_or(|t| t.elapsed() >= Duration::from_millis(200)) {
            looked = Some(Instant::now());
            let w = world.lock().unwrap_or_else(|p| p.into_inner()).clone();
            if w != seen {
                if let Some(r) = w.rules.clone().filter(|r| *r != router.rules) {
                    let g = router.set_rules(r, now);
                    send(&mut router, &mut conns, g, now);
                }
                router.ratings = w.ratings.clone();
                seen = w;
            }
            let silent = seen.playing.iter().filter(|b| !router.reports(b)).count();
            let g = router.set_silent(silent, now);
            send(&mut router, &mut conns, g, now);
        }
        let g = router.expire(us());
        send(&mut router, &mut conns, g, now);
        for m in router.done.drain(..) {
            write(m, clock_ms);
        }

        let mut wait_ms = 200u64;
        if let Some(d) = router.due() {
            wait_ms = wait_ms.min(d.saturating_sub(us()).div_ceil(1000));
        }
        let ids: Vec<u64> = conns.keys().copied().collect();
        let mut set = vec![libc::pollfd { fd: listener.as_raw_fd(), events: libc::POLLIN, revents: 0 }];
        set.extend(ids.iter().map(|id| libc::pollfd { fd: conns[id].stream.as_raw_fd(), events: libc::POLLIN, revents: 0 }));
        if unsafe { libc::poll(set.as_mut_ptr(), set.len() as libc::nfds_t, wait_ms as libc::c_int) } <= 0 {
            continue;
        }
        if set[0].revents != 0 {
            while let Ok((stream, _)) = listener.accept() {
                if stream.set_nonblocking(true).is_ok() && conns.len() < 256 {
                    conns.insert(next_id, Conn { stream, text: Vec::new() });
                    next_id += 1;
                }
            }
        }
        for (k, id) in ids.iter().enumerate() {
            if set[k + 1].revents == 0 {
                continue;
            }
            let Some(c) = conns.get_mut(id) else { continue };
            let mut closed = false;
            let mut buf = [0u8; 8192];
            loop {
                match c.stream.read(&mut buf) {
                    Ok(0) => {
                        closed = true;
                        break;
                    }
                    Ok(n) => {
                        c.text.extend_from_slice(&buf[..n]);
                        // a line longer than this is not a bot's
                        if c.text.len() > 65_536 {
                            closed = true;
                            break;
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                    Err(_) => {
                        closed = true;
                        break;
                    }
                }
            }
            let mut lines: Vec<Vec<u8>> = Vec::new();
            while let Some(end) = c.text.iter().position(|b| *b == b'\n') {
                lines.push(c.text.drain(..=end).collect());
            }
            for line in lines {
                let Ok(v) = serde_json::from_slice::<Value>(&line) else { continue };
                if v.get("t").and_then(Value::as_str) == Some("status") {
                    let mut o = router.to_json();
                    o["playing"] = json!(seen.playing);
                    if let Some(c) = conns.get_mut(id) {
                        let _ = c.stream.write(format!("{o}\n").as_bytes());
                    }
                    continue;
                }
                let Some(say) = Say::parse(&v) else { continue };
                let now = us();
                let g = router.hear(*id, say, now);
                send(&mut router, &mut conns, g, now);
            }
            if closed {
                conns.remove(id);
                let now = us();
                let g = router.gone(*id, now);
                send(&mut router, &mut conns, g, now);
            }
        }
    }
    for m in router.done.drain(..) {
        write(m, clock_ms);
    }
}

/// Takes the socket for ourselves. A socket file nobody answers on is a dead router's.
pub fn listen(path: &Path) -> Result<UnixListener, String> {
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if UnixStream::connect(path).is_ok() {
        return Err(format!("a router is running already ({})", path.display()));
    }
    let _ = std::fs::remove_file(path);
    UnixListener::bind(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Writes the log: one file an hour, `data/cores/<day>T<hour>.jsonl`, packed when the hour is over.
fn write_log(root: PathBuf, rx: std::sync::mpsc::Receiver<(Moved, i64)>) {
    crate::machine::set_thread_class(false);
    let dir = log_dir(&root);
    let mut open: Option<(String, std::io::BufWriter<std::fs::File>)> = None;
    let mut flushed = Instant::now();
    loop {
        let got = rx.recv_timeout(Duration::from_secs(1));
        if let Ok((m, clock)) = &got {
            let line = m.to_json(*clock);
            let hour = crate::online::utc_stamp()[..13].to_string();
            if open.as_ref().map(|o| o.0 != hour).unwrap_or(true) {
                drop(open.take());
                tidy(&dir, &hour);
                let room = crate::fights::disk_free(&root).is_none_or(|b| b > crate::fights::MIN_FREE_BYTES);
                if room && std::fs::create_dir_all(&dir).is_ok() {
                    open = std::fs::OpenOptions::new().create(true).append(true).open(dir.join(format!("{hour}.jsonl"))).ok().map(|f| (hour, std::io::BufWriter::new(f)));
                }
            }
            if let Some((_, f)) = open.as_mut() {
                let _ = writeln!(f, "{line}");
            }
        }
        if flushed.elapsed() > Duration::from_secs(2) || got.is_err() {
            flushed = Instant::now();
            if let Some((_, f)) = open.as_mut() {
                let _ = f.flush();
            }
        }
        if matches!(got, Err(std::sync::mpsc::RecvTimeoutError::Disconnected)) {
            return;
        }
    }
}

/// Packs the hours before `hour` and removes the ones older than `KEEP_DAYS`.
fn tidy(dir: &Path, hour: &str) {
    let old = Duration::from_secs(KEEP_DAYS as u64 * 86_400);
    for path in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()) {
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if !name.contains(".jsonl") {
            continue;
        }
        if path.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a > old) {
            let _ = std::fs::remove_file(&path);
        } else if name.ends_with(".jsonl") && !name.starts_with(hour) {
            let packed = dir.join(format!("{name}.gz"));
            let done = (|| -> std::io::Result<()> {
                let mut from = std::fs::File::open(&path)?;
                let mut to = flate2::write::GzEncoder::new(std::fs::File::create(&packed)?, flate2::Compression::default());
                std::io::copy(&mut from, &mut to)?;
                to.finish()?;
                Ok(())
            })();
            let _ = std::fs::remove_file(if done.is_ok() { &path } else { &packed });
        }
    }
}

/// `fleet cores`: runs until it is told to stop.
pub fn run(root: &Path, stop: &dyn Fn() -> bool) -> Result<(), String> {
    crate::machine::set_thread_class(true);
    let path = sock_path(root);
    let listener = listen(&path)?;
    let world = Arc::new(Mutex::new(World::default()));
    let mut last = None;
    look(root, &mut last, &world);
    {
        let (root, world) = (root.to_path_buf(), world.clone());
        std::thread::Builder::new()
            .name("world".into())
            .spawn(move || {
                crate::machine::set_thread_class(false);
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                    look(&root, &mut last, &world);
                }
            })
            .map_err(|e| e.to_string())?;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let log_root = root.to_path_buf();
    let log = std::thread::Builder::new().name("log".into()).spawn(move || write_log(log_root, rx)).map_err(|e| e.to_string())?;
    let w = world.lock().unwrap_or_else(|p| p.into_inner()).clone();
    eprintln!("cores: listening on {}, {} fast cores, in a match now: {}", path.display(), w.rules.unwrap_or_default().fast, if w.playing.is_empty() { "nobody".into() } else { w.playing.join(", ") });
    route(listener, world, move |m, clock| drop(tx.send((m, clock))), stop);
    let _ = std::fs::remove_file(&path);
    let _ = log.join();
    Ok(())
}

/// What the running router says of itself.
pub fn status(root: &Path) -> Result<Value, String> {
    let path = sock_path(root);
    let mut s = UnixStream::connect(&path).map_err(|e| format!("no router on {}: {e}", path.display()))?;
    s.write_all(b"{\"t\":\"status\"}\n").map_err(|e| e.to_string())?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let mut line = String::new();
    std::io::BufRead::read_line(&mut std::io::BufReader::new(s), &mut line).map_err(|e| e.to_string())?;
    serde_json::from_str(&line).map_err(|e| e.to_string())
}
