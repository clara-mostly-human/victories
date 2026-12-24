//! marshal: one ladder bot process.
//!
//!   marshal --bot <name> [--version v1] [--url wss://victrisarena.com/bot] [--matches N]
//!           --playbooks file.json [--log-dir dir] [--token-file path] [--ladder id]
//!           [--fleet-db file [--release id] [--ours name,name]]
//!           [--prefer-address ip,ip] [--requeue-delay-ms N]
//!   --stdio --provisional: before each decision, also write a quick fallback turn marked
//!           "provisional": true (the gateway holds it in case the real one is late)
//!   --playbooks: the bot's file, which says where its networks are and what works them out (`mind::file`)
//!   --think-ms N: how long it thinks for a turn (450)
//!   --lines N: it searches N lines a turn, however long they take: for games on a machine that is too slow or too busy to go by time
//!   --local: play from this process although the file has a `link` to another Mac
//!   marshal --bot <name> --stdio      read server frames on stdin, write replies on stdout (tests)
//!
//! The token comes from ARENA_TOKEN, else from --token-file, else from <repo>/bots/<name>.
//! It is never printed or logged. SIGTERM or Ctrl-C finishes the current match, then exits.
//!
//! With --fleet-db every match is written to the fleet's shared results store.
//!
//! Exit codes: 0 done or stopped, 1 a ladder error that reconnecting cannot fix, 2 bad
//! arguments or no token, 3 another process is already running this bot, 4 the ladder
//! refused the version label (the supervisor starts us again under a new one).

use marshal::session::{Config, Out, Pace, Session};
use std::io::{BufRead, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

struct Args {
    bot: String,
    version: String,
    url: String,
    stdio: bool,
    matches: Option<u32>,
    playbooks: Option<PathBuf>,
    log_dir: Option<PathBuf>,
    token_file: Option<PathBuf>,
    ladder: Option<String>,
    fleet_db: Option<PathBuf>,
    release: Option<String>,
    ours: Vec<String>,
    prefer: Vec<std::net::IpAddr>,
    requeue_delay_ms: u64,
    provisional: bool,
    /// the local brain of a linked bot: the file's `link` is passed over
    local: bool,
    pace: Pace,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args {
        bot: String::new(),
        version: std::env::var("ARENA_VERSION").unwrap_or_else(|_| "v1".into()),
        url: std::env::var("ARENA_URL").unwrap_or_else(|_| "wss://victrisarena.com/bot".into()),
        stdio: false,
        matches: std::env::var("ARENA_MATCHES").ok().and_then(|s| s.parse().ok()),
        playbooks: None,
        log_dir: None,
        token_file: None,
        ladder: std::env::var("ARENA_LADDER").ok(),
        fleet_db: None,
        release: None,
        ours: Vec::new(),
        prefer: std::env::var("ARENA_PREFER_ADDRESS").map(|t| fleet::net::parse_addresses(&t)).unwrap_or_default(),
        requeue_delay_ms: 0,
        provisional: false,
        local: false,
        pace: Pace::Ms(450),
    };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let mut val = || it.next().ok_or(format!("{k} needs a value"));
        match k.as_str() {
            "--bot" => a.bot = val()?,
            "--version" => a.version = val()?,
            "--url" => a.url = val()?,
            "--matches" => a.matches = Some(val()?.parse().map_err(|_| "--matches needs a number")?),
            "--playbooks" => a.playbooks = Some(val()?.into()),
            "--log-dir" => a.log_dir = Some(val()?.into()),
            "--token-file" => a.token_file = Some(val()?.into()),
            "--ladder" => a.ladder = Some(val()?),
            "--stdio" => a.stdio = true,
            "--fleet-db" => a.fleet_db = Some(val()?.into()),
            "--release" => a.release = Some(val()?),
            // (a fleet from before says so of its scouts: there is nothing to try out in a bot's file any more)
            "--experiments" => {}
            "--provisional" => a.provisional = true,
            "--local" => a.local = true,
            "--think-ms" => a.pace = Pace::Ms(val()?.parse().map_err(|_| "--think-ms needs a number")?),
            "--lines" => a.pace = Pace::Lines(val()?.parse().map_err(|_| "--lines needs a number")?),
            "--prefer-address" => a.prefer = fleet::net::parse_addresses(&val()?),
            "--requeue-delay-ms" => a.requeue_delay_ms = val()?.parse().map_err(|_| "--requeue-delay-ms needs a number")?,
            "--ours" => a.ours = val()?.split(',').filter(|s| !s.is_empty()).map(str::to_string).collect(),
            other => return Err(format!("unknown option {other}")),
        }
    }
    if a.bot.is_empty() {
        return Err("--bot <name> is required".into());
    }
    Ok(a)
}

/// The repository root: two levels above this workspace's `crates/`, found from the executable.
fn repo_root() -> PathBuf {
    let mut p = std::env::current_exe().unwrap_or_default();
    // <repo>/field-marshal/target/<profile>/marshal
    for _ in 0..4 {
        p.pop();
    }
    p
}

fn read_token(a: &Args) -> Result<String, String> {
    if let Ok(t) = std::env::var("ARENA_TOKEN") {
        if !t.trim().is_empty() {
            return Ok(t.trim().to_string());
        }
    }
    let path = a.token_file.clone().unwrap_or_else(|| repo_root().join("bots").join(&a.bot));
    std::fs::read_to_string(&path)
        .map(|s| s.split_whitespace().collect::<String>())
        .map_err(|e| format!("no token: set ARENA_TOKEN or put it in {} ({e})", path.display()))
}

/// One process per bot: a second connection with the same token throws the first one off
/// the ladder ("replaced"), so a bot name is held with a file lock for as long as we run.
fn lock_bot(bot: &str) -> Result<std::fs::File, String> {
    let dir = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join(".victris").join("run");
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let path = dir.join(format!("{bot}.lock"));
    let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(_) => Err(format!("{bot} is already running (lock {})", path.display())),
    }
}

fn run_stdio(mut session: Session, provisional: bool) {
    let stdin = std::io::stdin();
    if provisional {
        session.early = Some(Box::new(|frame: String| {
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{frame}");
            let _ = out.flush();
        }));
    }
    // Not locked for the whole run: the fallback above writes in the middle of a decision.
    let mut out = std::io::stdout();
    // Frames are read on a thread of their own, so this thread can think on between ticks and
    // still see the next frame within a few milliseconds of its arrival.
    // Each frame carries the moment it arrived. After a stall on the connection the ladder's
    // frames come in a burst: a frame with a newer observation behind it is answered at once
    // (the ladder has moved past it), and the newest gets what is left of the think time
    // after its wait, so the bot catches up instead of thinking in full on stale positions
    // (2026-11-22: a 2.5 s stall cost foot-soldier two turns at 450 ms).
    let (tx, rx) = std::sync::mpsc::channel::<(Instant, String)>();
    std::thread::spawn(move || {
        for line in stdin.lock().lines() {
            let Ok(line) = line else { break };
            if tx.send((Instant::now(), line)).is_err() {
                break;
            }
        }
    });
    let mut queued: std::collections::VecDeque<(Instant, String)> = std::collections::VecDeque::new();
    loop {
        if queued.is_empty() {
            match rx.recv() {
                Ok(x) => queued.push_back(x),
                Err(_) => break,
            }
        }
        while let Ok(x) = rx.try_recv() {
            queued.push_back(x);
        }
        let Some((arrived, line)) = queued.pop_front() else { continue };
        if line.trim().is_empty() {
            continue;
        }
        session.frame_wait_ms = if !queued.is_empty() && is_observation(&line) && queued.iter().any(|(_, l)| is_observation(l)) {
            u64::MAX
        } else {
            // A few milliseconds is the normal hand-over (a ponder slice): not a wait.
            let w = arrived.elapsed().as_millis() as u64;
            if w < 5 { 0 } else { w }
        };
        let mut sent_turn = false;
        for o in session.handle(&line, arrived) {
            match o {
                Out::Send(s) => {
                    let _ = writeln!(out, "{s}");
                    let _ = out.flush();
                    sent_turn |= session.in_match();
                }
                Out::RequeueAfter(_) => {
                    // Behind a pipe the other side owns the connection: say what we would do.
                    let _ = writeln!(out, "{}", session.queue_frame());
                    let _ = out.flush();
                }
                Out::Reconnect => {
                    let _ = writeln!(out, r#"{{"type":"reconnect"}}"#);
                    let _ = out.flush();
                }
                Out::Fatal(code) => {
                    // Behind the gateway: say why, so it can act (a new label for version_limit).
                    let _ = writeln!(out, "{}", serde_json::json!({ "type": "fatal", "code": code }));
                    let _ = out.flush();
                    return;
                }
                Out::Done => return,
            }
        }
        session.frame_wait_ms = 0;
        // Told that another turn was played than ours: the time until the next frame is still ours.
        sent_turn |= session.in_match() && line.contains(r#""type":"played""#);
        if sent_turn && queued.is_empty() {
            if let Some(x) = ponder_until_next_frame(&mut session, &rx) {
                queued.push_back(x);
            }
        }
    }
}

/// A ladder observation (the frames worth a decision). Parsed only while frames are queued.
fn is_observation(line: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(line).ok().is_some_and(|v| v.get("type").and_then(serde_json::Value::as_str) == Some("observation"))
}

/// How long the bot thinks on after its turn when no frame comes.
const PONDER: Duration = Duration::from_millis(1500);

/// Goes on with the search in short parts until the next frame arrives (or there is nothing to go on with, or 1.5 s have gone by without a frame), and returns
/// that frame.
fn ponder_until_next_frame(session: &mut Session, rx: &std::sync::mpsc::Receiver<(Instant, String)>) -> Option<(Instant, String)> {
    let started = Instant::now();
    while started.elapsed() < PONDER {
        match rx.try_recv() {
            Ok(line) => return Some(line),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => return None,
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
        if session.ponder(u32::MAX) == 0 { return None; }
    }
    None
}

fn set_timeouts(ws: &mut WebSocket<MaybeTlsStream<TcpStream>>, read: Duration) {
    let tcp: Option<&TcpStream> = match ws.get_ref() {
        MaybeTlsStream::Plain(s) => Some(s),
        MaybeTlsStream::NativeTls(s) => Some(s.get_ref()),
        _ => None,
    };
    if let Some(s) = tcp {
        let _ = s.set_read_timeout(Some(read));
        let _ = s.set_write_timeout(Some(Duration::from_secs(10)));
        let _ = s.set_nodelay(true);
    }
}

enum Closed {
    Done,
    Fatal(String),
    Dropped(String),
    /// closed by us after a slow match, to try another address
    Slow(Option<std::net::IpAddr>),
}

/// One connection: queue, then answer frames until the socket closes or we are done.
fn run_connection(session: &mut Session, url: &str, token: &str, stop: &AtomicBool, prefer: &[std::net::IpAddr], avoid: &[std::net::IpAddr]) -> Closed {
    // The address is ours to choose: the ladder's edge addresses are not equally fast.
    let (mut ws, remote) = match fleet::net::connect(url, token, prefer, avoid) {
        Ok(x) => x,
        Err(e) if e.starts_with("bad url") || e.starts_with("token has") => return Closed::Fatal(e),
        Err(e) => return Closed::Dropped(e),
    };
    session.remote = Some(remote.to_string());
    set_timeouts(&mut ws, Duration::from_secs(1));
    if let Err(e) = ws.send(Message::Text(session.queue_frame())) {
        return Closed::Dropped(format!("send failed: {e}"));
    }
    let mut last_heard = Instant::now();
    let mut last_ping = Instant::now();
    // when to send `queue` again after the server refused it
    let mut requeue_at: Option<Instant> = None;
    loop {
        if let Some(at) = requeue_at {
            if session.in_match() {
                requeue_at = None;
            } else if Instant::now() >= at && !stop.load(Ordering::Relaxed) {
                requeue_at = None;
                if let Err(e) = ws.send(Message::Text(session.queue_frame())) {
                    return Closed::Dropped(format!("send failed: {e}"));
                }
            }
        }
        if stop.load(Ordering::Relaxed) {
            session.stop_after_match = true;
            if !session.in_match() {
                let _ = ws.send(Message::Text(r#"{"type":"leave"}"#.into()));
                let _ = ws.close(None);
                return Closed::Done;
            }
        }
        match ws.read() {
            Ok(Message::Text(text)) => {
                last_heard = Instant::now();
                for o in session.handle(&text, last_heard) {
                    match o {
                        Out::Send(s) => {
                            if let Err(e) = ws.send(Message::Text(s)) {
                                return Closed::Dropped(format!("send failed: {e}"));
                            }
                        }
                        Out::RequeueAfter(wait) => requeue_at = Some(Instant::now() + wait),
                        Out::Reconnect => {
                            let _ = ws.send(Message::Text(r#"{"type":"leave"}"#.into()));
                            let _ = ws.close(None);
                            return Closed::Slow(Some(remote));
                        }
                        Out::Done => {
                            let _ = ws.close(None);
                            return Closed::Done;
                        }
                        Out::Fatal(code) => {
                            let _ = ws.close(None);
                            return Closed::Fatal(code);
                        }
                    }
                }
            }
            Ok(Message::Close(_)) => return Closed::Dropped("server closed the connection".into()),
            Ok(_) => last_heard = Instant::now(), // ping, pong or binary
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                // Quiet is normal while queued. Probe the connection, and give up on a dead one.
                if last_heard.elapsed() > Duration::from_secs(60) {
                    return Closed::Dropped("no traffic for 60 s".into());
                }
                if last_ping.elapsed() > Duration::from_secs(20) {
                    last_ping = Instant::now();
                    if let Err(e) = ws.send(Message::Ping(Vec::new())) {
                        return Closed::Dropped(format!("ping failed: {e}"));
                    }
                }
            }
            Err(e) => return Closed::Dropped(format!("read failed: {e}")),
        }
    }
}

// The highest scheduling class an ordinary process may ask for on a Mac: ahead of any batch
// work at the default class, kept on the performance cores. Threads started later (the
// search's) inherit it. 2026-11-19: under load from other work the bots lost turns.
#[cfg(target_os = "macos")]
extern "C" {
    fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
}

fn main() {
    #[cfg(target_os = "macos")]
    unsafe {
        // QOS_CLASS_USER_INTERACTIVE
        pthread_set_qos_class_self_np(0x21, 0);
    }
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("marshal: {e}");
            std::process::exit(2);
        }
    };
    let wrong = |why: String| -> ! {
        eprintln!("marshal: {why}");
        std::process::exit(2);
    };
    let Some(path) = &args.playbooks else { wrong("--playbooks <the bot's file> is required".into()) };
    let of = |e: String| format!("{}: {e}", path.display());
    let file: serde_json::Value = std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string())).unwrap_or_else(|e| wrong(of(e)));
    // Two brains: this process only passes the frames on (see `marshal::link`).
    if let Some(link) = marshal::link::Link::from_json(&file).filter(|_| args.stdio && !args.local) {
        let mut near = std::process::Command::new(std::env::current_exe().unwrap_or_else(|_| "marshal".into()));
        near.args(std::env::args_os().skip(1)).arg("--local");
        std::process::exit(marshal::link::run(&link, &args.bot, near, args.log_dir.clone()));
    }
    let (mind, plays) = marshal::mind::file::read(&file).unwrap_or_else(|e| wrong(of(e)));
    let cfg = Config {
        bot: args.bot.clone(),
        version: args.version.clone(),
        ladder_id: args.ladder.clone(),
        plays,
        pace: args.pace,
        log_dir: args.log_dir.clone(),
        max_matches: args.matches,
        requeue_delay: Duration::from_millis(args.requeue_delay_ms),
        listener: args.fleet_db.as_ref().map(|db| {
            Box::new(marshal::fleet_hook::FleetHook::new(db.clone(), &args.bot, &args.version, args.release.clone(), args.ours.clone())) as Box<dyn marshal::session::Listener>
        }),
    };
    let session = Session::new(cfg, mind);
    if args.stdio {
        run_stdio(session, args.provisional);
        return;
    }
    let mut session = session;
    let token = match read_token(&args) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("marshal: {e}");
            std::process::exit(2);
        }
    };
    let _lock = match lock_bot(&args.bot) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("marshal: {e}");
            std::process::exit(3);
        }
    };
    let stop = Arc::new(AtomicBool::new(false));
    {
        let stop = stop.clone();
        let _ = ctrlc::set_handler(move || stop.store(true, Ordering::Relaxed));
    }
    eprintln!("[{}] starting as {} on {}", args.bot, args.version, args.url);
    // Reconnect and queue again; the ladder resumes a match in progress by sending hello and
    // the current observation. A connection that had been working is replaced at once: a
    // match keeps running at about 13 ticks a second while we are away, so every second of
    // waiting is a dozen turns not played. Repeated failures back off (1 s, doubling to 30 s).
    let mut delay = Duration::ZERO;
    // addresses that were slow for us, tried last from now on
    let mut avoid: Vec<std::net::IpAddr> = Vec::new();
    loop {
        let started = Instant::now();
        match run_connection(&mut session, &args.url, &token, &stop, &args.prefer, &avoid) {
            Closed::Slow(remote) => {
                if let Some(ip) = remote {
                    if !avoid.contains(&ip) {
                        avoid.push(ip);
                    }
                    // Every address has been slow once: start over and judge them afresh.
                    if avoid.len() >= 4 {
                        avoid.clear();
                    }
                }
                continue;
            }
            Closed::Done => {
                eprintln!("[{}] done: {} played, {}W {}L {}D", args.bot, session.played, session.wins, session.losses, session.draws);
                return;
            }
            Closed::Fatal(code) => {
                session.note("fatal", serde_json::json!(code));
                // 4 tells the supervisor that a new version label is the cure.
                std::process::exit(if code == "version_limit" { 4 } else { 1 });
            }
            Closed::Dropped(why) => {
                if stop.load(Ordering::Relaxed) && !session.in_match() {
                    return;
                }
                if started.elapsed() > Duration::from_secs(30) {
                    delay = Duration::ZERO; // it was a working connection
                }
                session.note("disconnected", serde_json::json!({ "why": why, "retry_in_s": delay.as_secs(), "in_match": session.in_match() }));
                std::thread::sleep(delay);
                delay = (delay * 2).clamp(Duration::from_secs(1), Duration::from_secs(30));
            }
        }
    }
}
