//! One bot's conversation with the ladder, independent of how the frames travel.
//!
//! `Session::handle` takes one server frame and returns what to send back. The WebSocket
//! client and the stdio test transport both drive it, so the message path tested locally
//! is the one used on the ladder.

use crate::mind::{Mind, Till};
use crate::tracker::{Sync, Tracker};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use victris_engine::geom::DIR_NAMES;
use victris_engine::hash::canonical_json;
use victris_engine::observe::View;
use victris_engine::turn::{AttackIn, DirIn, RawTurn, TargetIn};

/// Errors that reconnecting cannot fix: the bot stops.
pub const FATAL_CODES: [&str; 15] = [
    "missing_authorization",
    "invalid_token",
    "suspended",
    "banned",
    "retired",
    "account_banned",
    "account_required",
    "human_only",
    "replaced",
    "unknown_ladder",
    "ladder_closed",
    "enrollment_required",
    "wrong_ladder",
    "membership_revoked",
    "ladder_unavailable",
];

/// What is known about a match when it starts.
#[derive(Clone, Debug, Default)]
pub struct MatchInfo {
    pub match_id: String,
    pub opponent: String,
    pub map: String,
    /// our fighter id (1 or 2)
    pub seat: Option<i64>,
    pub seed: Option<i64>,
}

/// Who hears of every match as it begins and as it ends (the fleet's store: `fleet_hook`). Both calls happen outside the tick loop. They must return quickly
/// and must not panic.
pub trait Listener {
    /// `plays`: what decides (`Config::plays`).
    fn begun(&mut self, m: &MatchInfo, plays: &str);
    /// `line` is the match line as written to the log (result, reason, timings, damage).
    fn ended(&mut self, m: &MatchInfo, line: &Value);
}

/// How long the bot thinks for a turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    /// so many milliseconds at most, and less where the match's clock asks for it
    Ms(u64),
    /// so many lines, however long they take: for games on a machine that has no time to compare by
    Lines(u32),
}

pub struct Config {
    pub bot: String,
    pub version: String,
    pub ladder_id: Option<String>,
    /// what decides, in a few words for the log and the fleet's store: the networks and what works them out
    pub plays: String,
    pub pace: Pace,
    pub log_dir: Option<PathBuf>,
    /// stop after this many matches
    pub max_matches: Option<u32>,
    pub listener: Option<Box<dyn Listener>>,
    /// wait this long after a match before queueing again (0: at once)
    pub requeue_delay: std::time::Duration,
}

struct Match {
    id: String,
    opponent: String,
    map: String,
    info: MatchInfo,
    /// `None` when the match's rules or map could not be loaded: we play idle turns
    tracker: Option<Tracker>,
    last_turn: Option<(i32, RawTurn)>,
    think_us: Vec<u32>,
    /// from when the last observation came in until our answer to it went out: its wait behind other frames, and our thinking
    held: Option<std::time::Duration>,
    sims: u64,
    /// lines while waiting for the next frame
    pondered: u64,
    /// observations answered at once because a newer one was already queued, and ones whose
    /// think was cut by the time they had waited behind another
    frames_behind: u32,
    frames_waited: u32,
    /// turns that were thought of, and their new lines and those that the tree had already, together
    searched: u32,
    fresh_sum: u64,
    reused_sum: u64,
    /// time on the way (what was charged less the time we held it) of the last 10 turns, and turns whose think the
    /// network cut
    recent_wire: std::collections::VecDeque<u32>,
    net_capped: u32,
    rejected: u32,
    server_refusals: u32,
    panics: u32,
    /// ticks where the test harness supplied the true state, and how many the belief matched
    truth_checked: u32,
    truth_exact: u32,
    truth_diffs: HashMap<String, u32>,
    min_budget_ms: i64,
    /// what the server charged us for each turn, in ms: the drop in `budget_ms_left`
    /// between observations. It is our think time plus the trip there and back.
    charges: Vec<u32>,
    last_budget: Option<i64>,
    /// damage by source ("taken:ranged", "dealt:wall_slam", ...) and pickups, from events
    damage: std::collections::BTreeMap<String, i64>,
}

pub enum Out {
    Send(String),
    /// send `queue` after this long: the server refused us (a quota, most often), or this
    /// bot leaves the freed match slot to the flagship for a moment
    RequeueAfter(std::time::Duration),
    /// this connection is slow: open a new one, then queue
    Reconnect,
    /// the configured number of matches is done, or a stop was requested
    Done,
    Fatal(String),
}

pub struct Session {
    pub cfg: Config,
    cur: Option<Match>,
    pub played: u32,
    pub wins: u32,
    pub losses: u32,
    pub draws: u32,
    /// set from outside to stop after the current match
    pub stop_after_match: bool,
    /// times in a row the server refused to queue us
    refusals: u32,
    /// the ladder address this connection is on, when known
    pub remote: Option<String>,
    /// reconnects in a row made because the connection was slow
    slow_streak: u32,
    /// Where a quick fallback turn goes before the real decision is worked out (set when
    /// the engine runs behind the gateway). The ladder takes the first answer for a tick
    /// as final, so the fallback is not sent to it: the gateway holds it and uses it only
    /// if the real turn has not come by its deadline.
    pub early: Option<Box<dyn FnMut(String)>>,
    log: Option<std::fs::File>,
    log_day: String,
    /// behind the gateway: the state of the ladder connection as the gateway last told us
    gateway_connection: Option<String>,
    /// set by the frame loop before `handle`: how long this frame waited behind others, in
    /// ms, or u64::MAX when a newer observation is already queued (see Tracker::think_cap_ms)
    pub frame_wait_ms: u64,
    mind: Mind,
}

fn utc_day() -> String {
    // Civil date from days since the epoch (Howard Hinnant's algorithm).
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub fn turn_json(tick: i32, t: &RawTurn, e: &victris_engine::Engine) -> Value {
    let mut o = json!({ "tick": tick });
    if let DirIn::Dir(d) = t.mv {
        o["move"] = json!(DIR_NAMES[d as usize]);
    }
    if let DirIn::Dir(d) = t.dash {
        o["dash"] = json!(DIR_NAMES[d as usize]);
    }
    if let AttackIn::Named { attack, target } = t.attack {
        let name = &e.rules.attacks[attack as usize].name;
        o["attack"] = match target {
            TargetIn::Tile(p) => json!({ "name": name, "target": p }),
            _ => json!({ "name": name }),
        };
    }
    o
}

/// The turn a line made by `turn_json` stands for; a part it cannot read is left out.
pub fn turn_from_json(v: &Value, e: &victris_engine::Engine) -> RawTurn {
    let dir = |k: &str| v.get(k).and_then(Value::as_str).and_then(|d| DIR_NAMES.iter().position(|n| *n == d)).map_or(DirIn::None, |d| DirIn::Dir(d as u8));
    let mut t = RawTurn { mv: dir("move"), dash: dir("dash"), ..RawTurn::IDLE };
    if let Some(a) = v.get("attack") {
        let name = a.get("name").and_then(Value::as_str).unwrap_or("");
        if let Some(i) = e.rules.attacks.iter().position(|x| x.name == name) {
            let at = |k: usize| a.get("target").and_then(|p| p.get(k)).and_then(Value::as_i64).map(|x| x as i32);
            let target = match (at(0), at(1)) {
                (Some(x), Some(y)) => TargetIn::Tile([x, y]),
                _ => TargetIn::Missing,
            };
            t.attack = AttackIn::Named { attack: i as u8, target };
        }
    }
    t
}

/// How long the bot thinks on at a time while it waits for the next frame.
const A_PART: std::time::Duration = std::time::Duration::from_millis(5);

/// Paths where two JSON values differ, for the truth check's report.
fn diff_paths(a: &Value, b: &Value, path: &str, out: &mut Vec<String>) {
    if out.len() >= 8 || a == b {
        return;
    }
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x {
                match y.get(k) {
                    Some(w) => diff_paths(v, w, &format!("{path}.{k}"), out),
                    None => out.push(format!("{path}.{k}")),
                }
            }
            for k in y.keys() {
                if !x.contains_key(k) {
                    out.push(format!("{path}.{k}"));
                }
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (v, w)) in x.iter().zip(y).enumerate() {
                diff_paths(v, w, &format!("{path}[{i}]"), out);
            }
        }
        _ => out.push(path.to_string()),
    }
}

impl Session {
    pub fn new(cfg: Config, mind: Mind) -> Session {
        Session { cfg, cur: None, played: 0, wins: 0, losses: 0, draws: 0, stop_after_match: false, refusals: 0, remote: None, slow_streak: 0, early: None, log: None, log_day: String::new(), gateway_connection: None, frame_wait_ms: 0, mind }
    }

    pub fn queue_frame(&self) -> String {
        let mut q = json!({ "type": "queue", "version": self.cfg.version });
        if let Some(l) = &self.cfg.ladder_id {
            q["ladder_id"] = json!(l);
        }
        q.to_string()
    }

    pub fn in_match(&self) -> bool {
        self.cur.is_some()
    }

    /// After a turn is sent, while the next observation is on its way, the search goes on below it, so that the next turn begins with more. Up to `lines` of
    /// them, for a few milliseconds. Returns how many: 0 when there is nothing to go on with. A panic in it costs nothing but these lines.
    pub fn ponder(&mut self, lines: u32) -> u32 {
        let Some(m) = self.cur.as_mut() else { return 0 };
        let mind = &mut self.mind;
        let n = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| mind.ponder(lines, Some(Instant::now() + A_PART)))).unwrap_or(0);
        m.pondered += n as u64;
        n
    }

    fn log(&mut self, mut line: Value) {
        let Some(dir) = self.cfg.log_dir.clone() else { return };
        let day = utc_day();
        if self.log.is_none() || self.log_day != day {
            let _ = std::fs::create_dir_all(&dir);
            let path = dir.join(format!("{}-{day}.jsonl", self.cfg.bot));
            self.log = std::fs::OpenOptions::new().create(true).append(true).open(path).ok();
            self.log_day = day;
        }
        line["ts"] = json!(now_ms());
        line["bot"] = json!(self.cfg.bot);
        line["version"] = json!(self.cfg.version);
        if let Some(f) = self.log.as_mut() {
            // One write call per line, so another writer appending to this file (the
            // gateway notes dropped connections here) can never land inside a line.
            let _ = f.write_all(format!("{line}\n").as_bytes());
        }
    }

    pub fn note(&mut self, kind: &str, detail: Value) {
        eprintln!("[{}] {kind}: {detail}", self.cfg.bot);
        self.log(json!({ "t": kind, "detail": detail }));
    }

    /// The longest that a turn and its observation were on the way together, of the last ten turns, in ms.
    pub fn worst_trip_ms(&self) -> Option<u32> {
        self.cur.as_ref().and_then(|m| m.recent_wire.iter().copied().max())
    }

    /// Handles one frame from the server, which came in at `arrived`.
    pub fn handle(&mut self, text: &str, arrived: Instant) -> Vec<Out> {
        let received = Instant::now();
        let msg: Value = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(e) => {
                self.note("bad_frame", json!(e.to_string()));
                return vec![];
            }
        };
        match msg.get("type").and_then(Value::as_str) {
            Some("hello") => self.on_hello(&msg),
            Some("observation") => self.on_observation(&msg, received, arrived),
            Some("end") => self.on_end(&msg),
            Some("error") => {
                let code = msg.get("code").and_then(Value::as_str).unwrap_or("?").to_string();
                self.note("server_error", json!({ "code": code, "message": msg.get("message"), "retry_after_s": msg.get("retry_after_s") }));
                if FATAL_CODES.contains(&code.as_str()) || code == "version_limit" {
                    // `version_limit`: the ladder will not take this version label any more
                    // ("versions can't be edited, register a new label"). Asking again with
                    // the same label never works; whoever started us must pick a new one.
                    vec![Out::Fatal(code)]
                } else if self.cur.is_none() {
                    // Refused while waiting for a match: without another `queue` the bot would
                    // sit unqueued until the connection is given up as dead. The usual cause
                    // is `quota_exceeded` on concurrent matches, which clears when one of the
                    // owner's matches ends, so ask again soon, a little later each time.
                    self.refusals += 1;
                    let wait = msg.get("retry_after_s").and_then(Value::as_u64).unwrap_or((2 + self.refusals as u64).min(15));
                    vec![Out::RequeueAfter(std::time::Duration::from_secs(wait.clamp(1, 120)))]
                } else {
                    vec![]
                }
            }
            Some("server_draining") => {
                self.note("server_draining", json!(msg.get("drain_deadline")));
                vec![]
            }
            Some("queued") => vec![],
            // -- from the gateway, when this process plays through it ------------------------
            Some("status") => {
                // The truth about the connection it holds for us. Worth a line when the
                // connection goes down or comes back, not once a second.
                let now = msg.get("connection").and_then(Value::as_str).map(str::to_string);
                if now != self.gateway_connection {
                    self.note("gateway_connection", json!({ "connection": now, "remote": msg.get("remote"), "why": msg.get("why"), "match": msg.get("match"), "tick": msg.get("tick") }));
                    self.gateway_connection = now;
                }
                vec![]
            }
            Some("ping") => {
                // The heartbeat, with what this process believes: the gateway compares it
                // with what is true and sets us right if we are out of step.
                let view = json!({
                    "type": "pong", "id": msg.get("id"),
                    "match": self.cur.as_ref().map(|m| m.id.clone()),
                    "tick": self.cur.as_ref().and_then(|m| m.last_turn.map(|(t, _)| t)),
                });
                vec![Out::Send(view.to_string())]
            }
            Some("sync") => {
                // We were out of step. A match start and the latest observation follow if
                // a match is on; if none is, the one we thought we were in is over.
                self.note("gateway_sync", json!({ "why": msg.get("why"), "match": msg.get("match"), "tick": msg.get("tick") }));
                if msg.get("match").map(Value::is_null).unwrap_or(true) {
                    self.cur = None;
                    self.mind.forget();
                }
                vec![]
            }
            Some("played") => {
                // From the link (see `link`): another brain's turn was played for this tick.
                // The next observation is read with it, not with ours.
                let tick = msg.get("tick").and_then(Value::as_i64).unwrap_or(-1) as i32;
                if let (Some(m), Some(turn)) = (self.cur.as_mut(), msg.get("turn")) {
                    if let (Some(t), Some((last, _))) = (m.tracker.as_ref(), m.last_turn) {
                        if last == tick {
                            m.last_turn = Some((tick, turn_from_json(turn, &t.engine)));
                        }
                    }
                }
                vec![]
            }
            Some("detach") => {
                // The gateway lets this process go (a new release, a new label): finish.
                self.note("gateway_detach", json!(msg.get("why")));
                vec![Out::Done]
            }
            other => {
                self.note("unknown_message", json!(other));
                vec![]
            }
        }
    }

    fn on_hello(&mut self, msg: &Value) -> Vec<Out> {
        self.refusals = 0;
        // Behind the gateway the engine cannot see the socket; the gateway says where it is.
        if let Some(r) = msg.get("_remote").and_then(Value::as_str) {
            self.remote = Some(r.to_string());
        }
        let id = msg.get("match_id").and_then(Value::as_str).unwrap_or("?").to_string();
        // The same match again means a reconnect: keep what we know.
        if self.cur.as_ref().map(|m| m.id != id).unwrap_or(true) {
            let opponent = msg.get("opponent").and_then(|o| o.get("name")).and_then(Value::as_str).unwrap_or("?").to_string();
            let map = msg.get("map_name").and_then(Value::as_str).unwrap_or("?").to_string();
            let info = MatchInfo {
                match_id: id.clone(),
                opponent: opponent.clone(),
                map: map.clone(),
                seat: msg.get("bot_id").and_then(Value::as_i64),
                seed: msg.get("seed_public").and_then(Value::as_i64),
            };
            if let Some(l) = self.cfg.listener.as_mut() { l.begun(&info, &self.cfg.plays); }
            let tracker = match Tracker::new(msg) {
                Ok(t) => Some(t),
                Err(e) => {
                    // Rules or a map this build cannot load: play safe (idle) and say so loudly.
                    self.note("safe_mode", json!({ "match": id, "why": e }));
                    None
                }
            };
            self.log(json!({
                "t": "hello", "match": id, "opponent": opponent, "playbook": self.cfg.plays, "map": map,
                "seat": msg.get("bot_id"), "seed": msg.get("seed_public"),
                "rules_version": msg.get("rules").and_then(|r| r.get("version")),
                "rules_hash": tracker.as_ref().map(|t| t.engine.rules.hash.clone()),
            }));
            self.cur = Some(Match {
                id,
                opponent,
                map,
                info,
                tracker,
                last_turn: None,
                think_us: Vec::new(),
                held: None,
                sims: 0,
                pondered: 0,
                frames_behind: 0,
                frames_waited: 0,
                searched: 0,
                fresh_sum: 0,
                reused_sum: 0,
                recent_wire: std::collections::VecDeque::new(),
                net_capped: 0,
                rejected: 0,
                server_refusals: 0,
                panics: 0,
                truth_checked: 0,
                truth_exact: 0,
                truth_diffs: HashMap::new(),
                min_budget_ms: i64::MAX,
                charges: Vec::new(),
                last_budget: None,
                damage: Default::default(),
            });
        }
        vec![Out::Send(json!({ "type": "ready" }).to_string())]
    }

    fn on_observation(&mut self, msg: &Value, received: Instant, arrived: Instant) -> Vec<Out> {
        let tick = msg.get("tick").and_then(Value::as_i64).unwrap_or(0) as i32;
        // The match is taken out while we work on it, so logging can borrow the session.
        let Some(mut m) = self.cur.take() else { return vec![Out::Send(json!({ "tick": tick }).to_string())] };
        let out = self.observe_in(&mut m, msg, tick, received);
        m.held = Some(arrived.elapsed());
        self.cur = Some(m);
        out
    }

    fn observe_in(&mut self, m: &mut Match, msg: &Value, tick: i32, received: Instant) -> Vec<Out> {
        let idle = json!({ "tick": tick }).to_string();
        let frame_wait = std::mem::take(&mut self.frame_wait_ms);
        let events: &[Value] = msg.get("events").and_then(Value::as_array).map(|a| a.as_slice()).unwrap_or(&[]);
        let my_id = msg.get("self").and_then(|s| s.get("id")).and_then(Value::as_i64);
        for e in events {
            // Damage by source, both ways, for the match line.
            let kind = e.get("kind").and_then(Value::as_str).unwrap_or("");
            let dmg = e.get("damage").and_then(Value::as_i64).unwrap_or(0);
            let source = match kind {
                "hit" => e.get("attack").and_then(Value::as_str).unwrap_or("?"),
                "wall_slam" => "wall_slam",
                _ => "",
            };
            if !source.is_empty() {
                let side = if e.get("target").and_then(Value::as_i64) == my_id { "taken" } else { "dealt" };
                *m.damage.entry(format!("{side}:{source}")).or_default() += dmg;
            }
            if kind == "zone_damage" && e.get("fighter").and_then(Value::as_i64) == my_id {
                *m.damage.entry("taken:zone".into()).or_default() += dmg;
            }
            if kind == "pickup" {
                let side = if e.get("fighter").and_then(Value::as_i64) == my_id { "mine" } else { "theirs" };
                *m.damage.entry(format!("pickup:{side}:{}", e.get("pickup").and_then(Value::as_str).unwrap_or("?"))).or_default() += 1;
            }
            if e.get("kind").and_then(Value::as_str) == Some("rejected") && e.get("fighter").and_then(Value::as_i64) == my_id {
                if e.get("part").and_then(Value::as_str) == Some("(message)") {
                    m.server_refusals += 1;
                } else {
                    m.rejected += 1;
                }
            }
        }
        if let Some(b) = msg.get("self").and_then(|s| s.get("budget_ms_left")).and_then(Value::as_i64) {
            m.min_budget_ms = m.min_budget_ms.min(b);
            if let Some(prev) = m.last_budget {
                let charge = (prev - b).clamp(0, 60_000) as u32;
                m.charges.push(charge);
                if let Some(held) = m.held {
                    let trip = charge.saturating_sub(held.as_millis() as u32);
                    if let Some(tracker) = m.tracker.as_ref() {
                        tracker.note_trip(trip);
                    }
                    m.recent_wire.push_back(trip);
                    if m.recent_wire.len() > 10 {
                        m.recent_wire.pop_front();
                    }
                }
            }
            m.last_budget = Some(b);
            // The search's think cap follows the budget the ladder says is left.
            if let Some(tracker) = m.tracker.as_ref() {
                tracker.note_budget_left(b);
            }
        }
        if let Some(tracker) = m.tracker.as_ref() {
            tracker.note_frame_wait(frame_wait);
            tracker.note_wire_worst(m.recent_wire.iter().copied().max().unwrap_or(0) as u64);
        }
        match frame_wait {
            0 => {}
            u64::MAX => m.frames_behind += 1,
            _ => m.frames_waited += 1,
        }
        let Some(tracker) = m.tracker.as_mut() else { return vec![Out::Send(idle)] };

        let view = match View::from_json(&tracker.engine, msg) {
            Ok(v) => v,
            Err(e) => {
                self.note("bad_observation", json!(e));
                return vec![Out::Send(idle)];
            }
        };
        let prev = m.last_turn.filter(|(t, _)| *t + 1 == tick).map(|(_, turn)| turn);
        // A bug in the tracker or the search must cost one idle tick, never the match.
        let (mind, pace) = (&mut self.mind, self.cfg.pace);
        let mut early = self.early.take();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let sync = tracker.observe(&view, events, prev);
            let begun = Instant::now();
            let till = match pace {
                Pace::Ms(ms) => Till::Time(begun + std::time::Duration::from_millis(tracker.think_cap_ms(ms))),
                Pace::Lines(n) => Till::Lines(n),
            };
            // (a first turn, to be played if this one comes too late)
            let mut first = |turn: RawTurn| {
                let Some(emit) = early.as_mut() else { return };
                let mut frame = turn_json(tick, &turn, &tracker.engine);
                frame["provisional"] = json!(true);
                emit(frame.to_string());
            };
            let thought = mind.think(tracker, till, Some(&mut first));
            tracker.charge_think(begun.elapsed());
            (sync, thought)
        }));
        self.early = early;
        let (sync, thought) = match result {
            Ok(x) => x,
            Err(_) => {
                m.panics += 1;
                self.mind.forget();
                tracker.belief = None; // start again from the next observation
                m.last_turn = Some((tick, RawTurn::IDLE));
                self.note("panic", json!({ "tick": tick }));
                return vec![Out::Send(idle)];
            }
        };

        // Test harness only: the true state rides along and the belief is compared with it.
        let mut truth_note = Value::Null;
        if let (Some(truth), Some(belief)) = (msg.get("_truth"), tracker.belief.as_ref()) {
            m.truth_checked += 1;
            let mut ours = String::new();
            tracker.engine.state_json(belief, &mut ours);
            // `state_end` of an idle fighter is a leftover the rules never read again.
            let mut truth = truth.clone();
            let mut ours_v: Value = serde_json::from_str(&ours).unwrap_or(Value::Null);
            for v in [&mut truth, &mut ours_v] {
                if let Some(fs) = v.get_mut("fighters").and_then(Value::as_array_mut) {
                    for f in fs {
                        if f.get("state").and_then(Value::as_str) == Some("idle") {
                            f["state_end"] = json!(0);
                        }
                    }
                }
            }
            let truth = &truth;
            ours.clear();
            canonical_json(&ours_v, &mut ours);
            let mut theirs = String::new();
            canonical_json(truth, &mut theirs);
            if ours == theirs {
                m.truth_exact += 1;
            } else {
                let mut paths = Vec::new();
                diff_paths(&ours_v, truth, "", &mut paths);
                // Name the fighter by role so counts add up across seats.
                let me = tracker.me;
                let label: Vec<String> = paths
                    .iter()
                    .map(|p| p.replace(&format!(".fighters[{me}]"), ".me").replace(&format!(".fighters[{}]", 1 - me), ".enemy"))
                    .map(|p| p.split('[').next().unwrap_or("").to_string())
                    .collect();
                let mut key: Vec<String> = label;
                key.sort();
                key.dedup();
                let key = key.join(" ");
                *m.truth_diffs.entry(format!("{}|{}", if tracker.enemy_visible { "seen" } else { "unseen" }, key)).or_default() += 1;
                truth_note = json!(paths);
            }
        }

        let send = thought.as_ref().map_or(RawTurn::IDLE, |h| h.turn);
        let turn = turn_json(tick, &send, &tracker.engine);
        m.last_turn = Some((tick, send));
        let us = received.elapsed().as_micros() as u32;
        m.think_us.push(us);
        // (its value from our side)
        let lines = thought.as_ref().map_or(0, |h| h.lines + h.kept);
        let score = thought.as_ref().map_or(0.0, |h| if tracker.me == 0 { h.value } else { -h.value } as f64);
        let why = if thought.is_none() { "no thought" } else if tracker.enemy_visible { "seen" } else { "unseen" };
        m.sims += lines as u64;
        let mut line = json!({
            "t": "tick", "match": m.id, "tick": tick, "us": us, "sync": sync.name(), "sims": lines,
            "why": why, "score": (score * 100.0).round() / 100.0, "turn": turn,
            "hp": [view.me.hp, view.enemy.as_ref().map(|e| e.hp)], "enemy_seen": view.enemy.is_some(),
            "budget_ms": msg.get("self").and_then(|s| s.get("budget_ms_left")),
            "truth_diff": truth_note,
        });
        if let Some(h) = &thought {
            // the turn was drawn: what for, and how often the most searched one comes
            if let Some(x) = h.mixed.as_ref().filter(|x| x.shares.len() > 1) {
                line["mixed"] = json!([(x.gain * 1000.0).round() / 1000.0, (x.shares[0].1 * 100.0).round() / 100.0, x.shares.len()]);
            }
            line["fresh"] = json!(h.lines);
            line["reused"] = json!(h.kept);
            m.searched += 1;
            m.fresh_sum += h.lines as u64;
            m.reused_sum += h.kept as u64;
        }
        let net_cap = tracker.net_cap_ms.get();
        if net_cap > 0 {
            line["net_cap_ms"] = json!(net_cap);
            line["wire_ms"] = json!(m.recent_wire.iter().copied().max().unwrap_or(0));
            m.net_capped += 1;
        }
        if frame_wait > 0 {
            line["waited_ms"] = if frame_wait == u64::MAX { json!("behind") } else { json!(frame_wait) };
        }
        if sync == Sync::Mismatch {
            let why: String = tracker.last_mismatch.take().unwrap_or_default().chars().take(1500).collect();
            let detail = json!({ "match": m.id, "tick": tick, "why": why, "events": events });
            self.note("prediction_mismatch", detail);
        }
        self.log(line);
        vec![Out::Send(turn.to_string())]
    }

    fn on_end(&mut self, msg: &Value) -> Vec<Out> {
        self.mind.forget();
        self.played += 1;
        let result = msg.get("result").and_then(Value::as_str).unwrap_or("?").to_string();
        match result.as_str() {
            "win" => self.wins += 1,
            "loss" => self.losses += 1,
            _ => self.draws += 1,
        }
        let mut slow = false;
        if let Some(mut m) = self.cur.take() {
            m.think_us.sort_unstable();
            let pct = |p: f64| m.think_us.get(((m.think_us.len() as f64 - 1.0) * p).max(0.0) as usize).copied().unwrap_or(0);
            m.charges.sort_unstable();
            let charge = |p: f64| m.charges.get(((m.charges.len() as f64 - 1.0) * p).max(0.0) as usize).copied().unwrap_or(0);
            // Turns charged a full second were lost to the limit, whatever we sent.
            let lost = m.charges.iter().filter(|c| **c >= 1000).count();
            // A connection is slow when the trip, not the thinking, eats the turn. Speed
            // belongs to the connection and stays with it for life; the same address can be
            // fast on one connection and slow on the next.
            // (ARENA_SLOW_P50_MS moves the 180 ms line; the local tests set it to 0.)
            let line = std::env::var("ARENA_SLOW_P50_MS").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(180);
            // One lost turn is not enough to call a connection slow: on 2026-11-18 a single
            // one moved the flagship off an address that was otherwise fine. Two are.
            slow = m.charges.len() >= 20 && ((charge(0.5) > line && pct(0.5) < 50_000) || lost >= 2);
            let mut diffs: Vec<(&String, &u32)> = m.truth_diffs.iter().collect();
            diffs.sort_by(|a, b| b.1.cmp(a.1));
            let line = json!({
                "t": "match", "match": m.id, "opponent": m.opponent, "opponent_version": msg.get("opponent_version"),
                "playbook": self.cfg.plays, "map": m.map, "result": result, "reason": msg.get("reason"),
                "final_tick": msg.get("final_tick"), "rating_change": msg.get("rating_change"), "voided": msg.get("voided"),
                "replay_url": msg.get("replay_url"),
                "think_us": { "p50": pct(0.5), "p99": pct(0.99), "max": m.think_us.last() },
                "sims": m.sims, "pondered": m.pondered, "frames_behind": m.frames_behind, "frames_waited": m.frames_waited, "net_capped": m.net_capped, "fresh_avg": if m.searched > 0 { json!((m.fresh_sum as f64 / m.searched as f64).round()) } else { Value::Null }, "reused_avg": if m.searched > 0 { json!((m.reused_sum as f64 / m.searched as f64).round()) } else { Value::Null }, "rejected_parts": m.rejected, "server_refusals": m.server_refusals, "panics": m.panics,
                "min_budget_ms": if m.min_budget_ms == i64::MAX { Value::Null } else { json!(m.min_budget_ms) },
                "charge_ms": if m.charges.is_empty() { Value::Null } else { json!({ "p50": charge(0.5), "p99": charge(0.99), "lost_turns": lost }) },
                "remote": self.remote,
                "slow_connection": slow,
                "tracking": m.tracker.as_ref().map(|t| t.stats.to_json()),
                "damage": m.damage,
                "truth": if m.truth_checked > 0 {
                    json!({ "checked": m.truth_checked, "exact": m.truth_exact,
                            "diffs": diffs.iter().take(12).map(|(k, n)| json!([k, n])).collect::<Vec<_>>() })
                } else { Value::Null },
            });
            eprintln!(
                "[{}] {} vs {} on {} ({}, tick {})",
                self.cfg.bot,
                result,
                m.opponent,
                m.map,
                msg.get("reason").and_then(Value::as_str).unwrap_or("?"),
                msg.get("final_tick").and_then(Value::as_i64).unwrap_or(-1)
            );
            if let Some(l) = self.cfg.listener.as_mut() { l.ended(&m.info, &line); }
            self.log(line);
        }
        if self.stop_after_match || self.cfg.max_matches.map(|n| self.played >= n).unwrap_or(false) {
            vec![Out::Done]
        } else if slow && self.slow_streak < 4 {
            // Try another connection before the next match; give up after four in a row
            // so a ladder that is slow everywhere does not keep us reconnecting.
            self.slow_streak += 1;
            self.note("slow_connection", json!({ "remote": self.remote, "try": self.slow_streak }));
            vec![Out::Reconnect]
        } else {
            if !slow {
                self.slow_streak = 0;
            }
            if self.cfg.requeue_delay.is_zero() {
                vec![Out::Send(self.queue_frame())]
            } else {
                vec![Out::RequeueAfter(self.cfg.requeue_delay)]
            }
        }
    }
}
