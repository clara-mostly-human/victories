//! One bot, two brains: a stronger one on another Mac, and the local one for when it is late.
//!
//! With a `link` in the playbook file (`{"link": {"address": "host:port", "wait_ms": 620}, ..}`,
//! several addresses by commas)
//! the bot process behind the gateway decides nothing itself. It starts itself once more
//! without the link (`--local`) as the local brain, keeps a connection to the other Mac's
//! listener, whose brain is the same program over that connection, and hands every frame of a
//! match to both. The first final turn that may go out goes out, once a tick:
//!
//! - the other Mac's, whenever it comes first;
//! - the local one, once `wait_ms` have gone by since the observation came in, or at once while
//!   the other Mac is not there, has not started on this match, or has been late
//!   `SICK_AFTER` times in a row (its next turn in time ends that).
//!
//! The local brain's quick fallbacks go to the gateway as they come, so the gateway's own
//! deadline still finds one. A brain whose turn was not the one played is told so (`played`),
//! or its picture of the match would be off by our own turn.
//!
//! Only the ladder's frames cross the network: no token, and nothing the other side sends does
//! more than answer a tick.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::{Shutdown, TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// Late this many times in a row, the other Mac is not waited for any more.
pub const SICK_AFTER: u32 = 3;
/// Nothing heard from the other Mac for this long (it is pinged every 3 s): a new connection.
const SILENT: Duration = Duration::from_secs(12);
/// A write that takes longer than this has met a stalled connection.
const WRITE: Duration = Duration::from_millis(30);

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub address: String,
    pub wait_ms: u64,
}

impl Link {
    pub fn from_json(v: &Value) -> Option<Link> {
        let l = v.get("link")?;
        Some(Link { address: l.get("address")?.as_str()?.to_string(), wait_ms: l.get("wait_ms").and_then(Value::as_u64).unwrap_or(620) })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Far,
    Near,
}

/// One tick that waits for its turn.
struct Pending {
    tick: i64,
    since: Instant,
    near: Option<String>,
}

/// The turn that went out for a tick, for the brain that answers after it.
struct Played {
    tick: i64,
    turn: Value,
}

/// Which turn goes out, and what the brains are told. No input or output of its own.
pub struct Desk {
    wait: Duration,
    /// the other Mac is connected, and has said `ready` for this match
    pub far_there: bool,
    pub far_ready: bool,
    pub late_streak: u32,
    pending: Option<Pending>,
    played: Option<Played>,
}

/// What to do after an event: a line for the gateway, and lines for the brains.
#[derive(Default, Debug)]
pub struct Do {
    pub gateway: Option<String>,
    pub far: Option<String>,
    pub near: Option<String>,
    /// for the log: the tick, whose turn went out, and how long after the observation, ms
    pub sent: Option<(i64, Who, f64)>,
}

impl Desk {
    pub fn new(wait_ms: u64) -> Desk {
        Desk { wait: Duration::from_millis(wait_ms), far_there: false, far_ready: false, late_streak: 0, pending: None, played: None }
    }

    /// A match begins or ends: nothing is waited for, and the other Mac has yet to say `ready`.
    pub fn new_match(&mut self) {
        self.pending = None;
        self.played = None;
        self.far_ready = false;
        self.late_streak = 0;
    }

    pub fn observation(&mut self, tick: i64, now: Instant) {
        self.pending = Some(Pending { tick, since: now, near: None });
    }

    fn waits_for_far(&self) -> bool {
        self.far_there && self.far_ready && self.late_streak < SICK_AFTER
    }

    /// When the local turn goes out if nothing else comes; `None` while there is none to send.
    pub fn due(&self) -> Option<Instant> {
        let p = self.pending.as_ref()?;
        p.near.as_ref()?;
        Some(if self.waits_for_far() { p.since + self.wait } else { p.since })
    }

    /// A final turn from one of the brains.
    pub fn turn(&mut self, who: Who, tick: i64, line: &str, now: Instant) -> Do {
        if who == Who::Far && !self.far_ready {
            return Do::default(); // for a match that is over, or from before it joined this one
        }
        if self.pending.as_ref().is_some_and(|p| p.tick == tick) {
            if who == Who::Near {
                if let Some(p) = self.pending.as_mut() {
                    p.near = Some(line.to_string());
                }
                return self.clock(now);
            }
            return self.send(Who::Far, line.to_string(), now);
        }
        // Too late: the other one's turn was played. Tell this one, unless they agree.
        let mut d = Do::default();
        if let Some(p) = self.played.as_ref().filter(|p| p.tick == tick) {
            if serde_json::from_str::<Value>(line).ok().as_ref() != Some(&p.turn) {
                let told = json!({ "type": "played", "tick": tick, "turn": p.turn }).to_string();
                match who {
                    Who::Far => d.far = Some(told),
                    Who::Near => d.near = Some(told),
                }
            }
        }
        d
    }

    /// The local turn, if it is time for it.
    pub fn clock(&mut self, now: Instant) -> Do {
        if self.due().is_some_and(|at| now >= at) {
            if let Some(line) = self.pending.as_mut().and_then(|p| p.near.take()) {
                return self.send(Who::Near, line, now);
            }
        }
        Do::default()
    }

    fn send(&mut self, who: Who, line: String, now: Instant) -> Do {
        let Some(p) = self.pending.take() else { return Do::default() };
        let turn: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
        let mut d = Do { sent: Some((p.tick, who, now.duration_since(p.since).as_secs_f64() * 1000.0)), ..Do::default() };
        match who {
            Who::Far => {
                self.late_streak = 0;
                // The local brain has answered already: it hears what was played instead.
                if let Some(near) = p.near {
                    if serde_json::from_str::<Value>(&near).ok().as_ref() != Some(&turn) {
                        d.near = Some(json!({ "type": "played", "tick": p.tick, "turn": turn }).to_string());
                    }
                }
            }
            Who::Near => {
                if self.far_there && self.far_ready {
                    self.late_streak += 1;
                }
            }
        }
        self.played = Some(Played { tick: p.tick, turn });
        d.gateway = Some(line);
        d
    }
}

enum Event {
    Gateway(String),
    GatewayGone,
    Near(String),
    NearGone,
    FarUp(u64, TcpStream),
    Far(u64, String),
    FarGone(u64, String),
}

/// A connection to the first of the addresses (`host:port`, by commas) that answers. The router
/// may give the other Mac a new address any day, so its name comes first and a number after it.
/// Only IPv4: the listener knows us by that address.
fn connect(addresses: &str) -> Result<TcpStream, String> {
    let mut why = "no address".to_string();
    for one in addresses.split(',').map(str::trim) {
        let all = match one.to_socket_addrs() {
            Ok(a) => a,
            Err(e) => {
                why = format!("{one}: {e}");
                continue;
            }
        };
        for a in all.filter(|a| a.is_ipv4()) {
            match TcpStream::connect_timeout(&a, Duration::from_secs(3)) {
                Ok(s) => return Ok(s),
                Err(e) => why = format!("{a}: {e}"),
            }
        }
    }
    Err(why)
}

/// Keeps a connection to the other Mac's listener, and passes on what its brain writes.
fn far_side(address: String, tx: Sender<Event>) {
    let mut n = 0u64;
    let mut wait = Duration::from_secs(1);
    loop {
        n += 1;
        let up = connect(&address)
            .and_then(|s| {
                let _ = s.set_nodelay(true);
                let _ = s.set_write_timeout(Some(WRITE));
                (&s).write_all(b"{\"link\":\"play\"}\n").map_err(|e| e.to_string())?;
                let w = s.try_clone().map_err(|e| e.to_string())?;
                Ok((s, w))
            });
        let why = match up {
            Ok((s, w)) => {
                wait = Duration::from_secs(1);
                if tx.send(Event::FarUp(n, w)).is_err() {
                    return;
                }
                for line in BufReader::new(s).lines() {
                    match line {
                        Ok(l) => {
                            if tx.send(Event::Far(n, l)).is_err() {
                                return;
                            }
                        }
                        Err(_) => break,
                    }
                }
                "the connection closed".to_string()
            }
            Err(e) => e,
        };
        if tx.send(Event::FarGone(n, why)).is_err() {
            return;
        }
        std::thread::sleep(wait);
        wait = (wait * 2).min(Duration::from_secs(15));
    }
}

/// Small frames there and back all the time while a match is on, over a connection of their own.
/// Between our frames (one there and one back in half a second) a Mac's Wi-Fi dozes off, and
/// the next one waits for it: measured 2026-12-23 between two Macs, 150 turns each, every tenth
/// round trip over 96 ms and the worst 197 without this, 30 and 49 with it.
fn keep_awake(address: String, on: Arc<AtomicBool>) {
    loop {
        let Some(s) = connect(&address).ok() else {
            std::thread::sleep(Duration::from_secs(15));
            continue;
        };
        let _ = s.set_nodelay(true);
        let _ = s.set_write_timeout(Some(Duration::from_secs(5)));
        if let Ok(mut back) = s.try_clone() {
            std::thread::spawn(move || {
                let _ = std::io::copy(&mut back, &mut std::io::sink());
            });
        }
        let mut w = &s;
        let mut ok = w.write_all(b"{\"link\":\"echo\"}\n").is_ok();
        while ok {
            std::thread::sleep(if on.load(Ordering::Relaxed) { Duration::from_millis(15) } else { Duration::from_millis(500) });
            ok = w.write_all(b"{\"tick\":0}\n").is_ok();
        }
        let _ = s.shutdown(Shutdown::Both);
        std::thread::sleep(Duration::from_secs(2));
    }
}

fn kind(v: &Value) -> &str {
    v.get("type").and_then(Value::as_str).unwrap_or("")
}

/// Runs the bot process as the link between the gateway (standard input and output), the local
/// brain (`near`, this program with the link left out) and the other Mac. Returns the exit code.
pub fn run(link: &Link, bot: &str, mut near: Command, log_dir: Option<PathBuf>) -> i32 {
    let say = |text: String| eprintln!("[{bot}] link: {text}");
    let mut child = match near.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn() {
        Ok(c) => c,
        Err(e) => {
            say(format!("cannot start the local brain: {e}"));
            return 1;
        }
    };
    let mut near_in: ChildStdin = child.stdin.take().expect("piped");
    let near_out = child.stdout.take().expect("piped");
    let (tx, rx) = channel::<Event>();
    let t = tx.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            let _ = t.send(Event::Gateway(line));
        }
        let _ = t.send(Event::GatewayGone);
    });
    let t = tx.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(near_out).lines().map_while(Result::ok) {
            let _ = t.send(Event::Near(line));
        }
        let _ = t.send(Event::NearGone);
    });
    let address = link.address.clone();
    std::thread::spawn(move || far_side(address, tx));
    let playing = Arc::new(AtomicBool::new(false));
    let (address, on) = (link.address.clone(), playing.clone());
    std::thread::spawn(move || keep_awake(address, on));

    let mut log = log_dir.and_then(|d| {
        let _ = std::fs::create_dir_all(&d);
        std::fs::OpenOptions::new().create(true).append(true).open(d.join("link.jsonl")).ok()
    });
    let mut note = move |v: Value| {
        if let Some(f) = log.as_mut() {
            let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
            let mut v = v;
            v["ts"] = json!(ms);
            let _ = writeln!(f, "{v}");
        }
    };

    let mut desk = Desk::new(link.wait_ms);
    let mut far: Option<(u64, TcpStream)> = None;
    let mut told_gone = false;
    let (mut heard, mut pinged) = (Instant::now(), Instant::now());
    // the match that is on: its start, the last observation and its tick
    let (mut hello, mut observation, mut match_id): (Option<String>, Option<(i64, String)>, String) = (None, None, String::new());
    let mut turns = [0u32; 2];
    let mut out = std::io::stdout();
    // Writes to the other Mac; a stalled or broken connection is closed (its reader says so).
    fn to_far(far: &Option<(u64, TcpStream)>, line: &str) {
        if let Some((_, s)) = far {
            let mut s: &TcpStream = s;
            if s.write_all(format!("{line}\n").as_bytes()).is_err() {
                let _ = s.shutdown(Shutdown::Both);
            }
        }
    }
    let code = loop {
        let now = Instant::now();
        let until = desk.due().map(|d| d.saturating_duration_since(now)).unwrap_or(Duration::from_secs(1)).min(Duration::from_secs(1));
        let event = match rx.recv_timeout(until) {
            Ok(e) => Some(e),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break 1,
        };
        let now = Instant::now();
        let mut d = Do::default();
        match event {
            None => d = desk.clock(now),
            Some(Event::GatewayGone) => break 0,
            Some(Event::NearGone) => break child.wait().ok().and_then(|s| s.code()).unwrap_or(1),
            Some(Event::Gateway(line)) => {
                let v: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
                match kind(&v) {
                    "hello" => {
                        desk.new_match();
                        turns = [0; 2];
                        match_id = v.get("match_id").and_then(Value::as_str).unwrap_or("").to_string();
                        hello = Some(line.clone());
                        observation = None;
                        to_far(&far, &line);
                    }
                    "observation" => {
                        let tick = v.get("tick").and_then(Value::as_i64).unwrap_or(0);
                        desk.observation(tick, now);
                        to_far(&far, &line);
                        observation = Some((tick, line.clone()));
                    }
                    "end" => {
                        to_far(&far, &line);
                        note(json!({ "t": "match", "match": match_id, "far": turns[0], "near": turns[1] }));
                        desk.new_match();
                        hello = None;
                        observation = None;
                    }
                    "sync" => {
                        to_far(&far, &line);
                        if v.get("match").map_or(true, Value::is_null) {
                            desk.new_match();
                            hello = None;
                            observation = None;
                        }
                    }
                    _ => {}
                }
                if writeln!(near_in, "{line}").and_then(|_| near_in.flush()).is_err() {
                    say("the local brain does not read".into());
                }
            }
            Some(Event::Near(line)) => {
                let v: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
                let tick = v.get("tick").and_then(Value::as_i64);
                match tick.filter(|_| kind(&v).is_empty() && v.get("provisional").is_none()) {
                    Some(tick) => d = desk.turn(Who::Near, tick, &line, now),
                    // `ready`, `queue`, a quick fallback, an answer to the gateway's ping
                    None => d.gateway = Some(line),
                }
            }
            Some(Event::FarUp(n, s)) => {
                say(format!("connected to {}", link.address));
                told_gone = false;
                heard = now;
                far = Some((n, s));
                desk.far_there = true;
                desk.far_ready = false;
                desk.late_streak = 0;
                if let Some(h) = &hello {
                    to_far(&far, h);
                    if let Some((_, o)) = &observation {
                        to_far(&far, o);
                    }
                }
            }
            Some(Event::FarGone(n, why)) => {
                if far.as_ref().map_or(true, |(m, _)| *m == n) {
                    far = None;
                    desk.far_there = false;
                    desk.far_ready = false;
                    d = desk.clock(now);
                }
                if !told_gone {
                    say(format!("{} is not there ({why}): the local brain plays", link.address));
                    told_gone = true;
                }
            }
            Some(Event::Far(n, line)) if far.as_ref().is_some_and(|(m, _)| *m == n) => {
                heard = now;
                let v: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
                if kind(&v) == "ready" {
                    desk.far_ready = hello.is_some();
                } else if let Some(tick) = v.get("tick").and_then(Value::as_i64).filter(|_| kind(&v).is_empty()) {
                    // Only the parts of a turn go on to the ladder, whatever else is in the line.
                    let mut turn = json!({ "tick": tick });
                    for k in ["move", "dash", "attack"] {
                        if let Some(x) = v.get(k) {
                            turn[k] = x.clone();
                        }
                    }
                    d = desk.turn(Who::Far, tick, &turn.to_string(), now);
                    if d.sent.is_none() {
                        note(json!({ "t": "late", "match": match_id, "tick": tick }));
                    }
                }
            }
            Some(Event::Far(..)) => {}
        }
        playing.store(hello.is_some(), Ordering::Relaxed);
        if let Some(line) = d.gateway {
            if writeln!(out, "{line}").and_then(|_| out.flush()).is_err() {
                break 0;
            }
        }
        if let Some(line) = d.near {
            let _ = writeln!(near_in, "{line}").and_then(|_| near_in.flush());
        }
        if let Some(line) = d.far {
            to_far(&far, &line);
        }
        if let Some((tick, who, ms)) = d.sent {
            turns[(who == Who::Near) as usize] += 1;
            note(json!({ "t": "turn", "match": match_id, "tick": tick, "by": if who == Who::Far { "far" } else { "near" }, "ms": ms.round() }));
        }
        if far.is_some() {
            if pinged.elapsed() > Duration::from_secs(3) {
                pinged = now;
                to_far(&far, r#"{"type":"ping","id":0}"#);
            }
            if heard.elapsed() > SILENT {
                if let Some((_, s)) = &far {
                    let _ = s.shutdown(Shutdown::Both);
                }
                heard = now;
            }
        }
    };
    if let Some((_, s)) = &far {
        let _ = s.shutdown(Shutdown::Both);
    }
    // The local brain ends when its input does; it has written its match by then.
    drop(near_in);
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        if !matches!(child.try_wait(), Ok(None)) {
            return code;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = child.kill();
    let _ = child.wait();
    code
}
