//! The router for the machine's fast cores (`fleet cores`).
//!
//! Every bot searches for about 450 ms a move, on one core of its own; a search can use a second
//! and a third. The machine has four fast cores and up to five bots, so what is spare goes where
//! it is worth most. A bot says at the start of each move what it sees (`Need`), starts
//! searching on its own core at once, and the router ranks everybody and answers with the number of cores
//! it may use. It ranks again whenever a move starts or ends, so a core can be taken back in the
//! middle of a move when another bot needs it more.
//!
//! The ranking is Mike's (2026-12-22), in points (`Rules`): an opponent within three tiles before
//! one out of sight, even or behind before twenty hp ahead, idle bots give their share up. The
//! smaller signals (the best two moves close together, a fighter about to die, a strong
//! opponent, a short clock) add up to less than any one of his rules decides.
//!
//! What it never does: a bot never asks for its first core and never waits for an answer. A bot
//! that dies closes its socket and its cores are free at once; one that hangs loses them when
//! its move should have ended; a router that dies leaves every bot on one core.
//!
//! - this file: the points and the sharing out, with no clock and no socket of their own, so tests
//!   and `replay` run exactly what the live router runs.
//! - `serve`: the process: a Unix socket (`data/run/cores.sock`), the log (`data/cores/`).
//! - `client`: the bot's side.
//! - `replay`: moves from a log run through the router again; and the summary of a log.

pub mod client;
pub mod replay;
pub mod serve;

use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

/// What a bot reports at the start of a move.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Need {
    pub tick: i64,
    /// is the opponent in sight
    pub seen: bool,
    /// tiles to the opponent, diagonals counting one, when it is in sight
    pub away: Option<i64>,
    /// ticks since it was last in sight; none when it has not been seen yet
    pub lost: Option<i64>,
    /// our hp and the opponent's, as we know them
    pub hp: Option<[i64; 2]>,
    /// how far apart the two most searched moves are, as a share of the search so far (0: level,
    /// 1: all on one move); none when the search starts from nothing
    pub gap: Option<f64>,
    /// the think time the bot is set to, and what its clock and the network left it for this move
    pub asked_ms: f64,
    pub cap_ms: f64,
}

impl Need {
    pub fn from_json(v: &Value) -> Need {
        let int = |k: &str| v.get(k).and_then(Value::as_i64);
        let num = |k: &str| v.get(k).and_then(Value::as_f64);
        let hp = v.get("hp").and_then(Value::as_array).and_then(|a| Some([a.first()?.as_i64()?, a.get(1)?.as_i64()?]));
        Need {
            tick: int("tick").unwrap_or(0),
            seen: v.get("seen").and_then(Value::as_bool).unwrap_or(false),
            away: int("away"),
            lost: int("lost"),
            hp,
            gap: num("gap"),
            asked_ms: num("asked").unwrap_or(0.0),
            cap_ms: num("cap").unwrap_or(0.0),
        }
    }
    /// Writes the fields into an object (absent ones are left out).
    pub fn put(&self, o: &mut Value) {
        o["tick"] = json!(self.tick);
        o["seen"] = json!(self.seen);
        if let Some(x) = self.away {
            o["away"] = json!(x);
        }
        if let Some(x) = self.lost {
            o["lost"] = json!(x);
        }
        if let Some(x) = self.hp {
            o["hp"] = json!(x);
        }
        if let Some(x) = self.gap {
            o["gap"] = json!((x * 1000.0).round() / 1000.0);
        }
        o["asked"] = json!(self.asked_ms);
        o["cap"] = json!(self.cap_ms);
    }
}

/// The points, the machine, and what a core is worth: `"cores": { ... }` in `fleet/bots.json`.
#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    /// fast cores the machine has (the M4: four); 0 hands nothing out
    pub fast: usize,
    /// lines a second on 1, 2, 3 ... cores against one: what the next core adds is what it is
    /// worth. A search never gets more cores than there are numbers here.
    pub gain: Vec<f64>,
    /// opponent in sight: within `near` tiles, within `mid`, further
    pub near: i64,
    pub mid: i64,
    pub sight: [f64; 3],
    /// opponent out of sight, for this many ticks after it was last seen
    pub lost_ticks: i64,
    pub lost: f64,
    /// even or behind on hp; the points fall to nothing at `lead` hp ahead
    pub even: f64,
    pub lead: f64,
    /// the best two moves level; falls to nothing when they are `gap` of the search apart
    pub unclear: f64,
    pub gap: f64,
    /// either fighter at `dying_hp` or less (two shots)
    pub dying: f64,
    pub dying_hp: i64,
    /// an opponent of the second rating or more; nothing at the first, in proportion between
    pub strong: f64,
    pub ratings: [f64; 2],
    /// the clock or the network has cut the move short: in proportion to the time lost
    pub clock: f64,
}

impl Default for Rules {
    fn default() -> Rules {
        Rules {
            fast: 4,
            // measured on the mini beside the live bots, 2026-12-22 (512x256 network, columns,
            // 450 ms, one search, mean of four runs): 406k lines a second on one core, 592k on
            // two, 734k on three
            gain: vec![1.0, 1.46, 1.81],
            near: 3,
            mid: 6,
            sight: [100.0, 60.0, 40.0],
            lost_ticks: 5,
            lost: 25.0,
            even: 50.0,
            lead: 20.0,
            unclear: 15.0,
            gap: 0.3,
            dying: 10.0,
            dying_hp: 24,
            strong: 15.0,
            ratings: [2400.0, 2900.0],
            clock: 5.0,
        }
    }
}

impl Rules {
    /// From `fleet/bots.json` (the whole file); what is not named stays as it is by default.
    pub fn from_json(file: &Value) -> Rules {
        let mut r = Rules::default();
        let Some(c) = file.get("cores") else { return r };
        let num = |k: &str, x: &mut f64| {
            if let Some(v) = c.get(k).and_then(Value::as_f64).filter(|v| v.is_finite() && *v >= 0.0) {
                *x = v;
            }
        };
        let int = |k: &str, x: &mut i64| {
            if let Some(v) = c.get(k).and_then(Value::as_i64).filter(|v| *v >= 0) {
                *x = v;
            }
        };
        let list = |k: &str| c.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).collect::<Vec<f64>>());
        if let Some(v) = c.get("fast").and_then(Value::as_u64) {
            r.fast = (v as usize).min(64);
        }
        if let Some(g) = list("gain").filter(|g| !g.is_empty() && g[0] > 0.0) {
            r.gain = g;
        }
        if let Some(s) = list("sight").filter(|s| s.len() == 3) {
            r.sight = [s[0], s[1], s[2]];
        }
        if let Some(s) = list("ratings").filter(|s| s.len() == 2 && s[1] > s[0]) {
            r.ratings = [s[0], s[1]];
        }
        int("near", &mut r.near);
        int("mid", &mut r.mid);
        int("lost_ticks", &mut r.lost_ticks);
        int("dying_hp", &mut r.dying_hp);
        num("lost", &mut r.lost);
        num("even", &mut r.even);
        num("lead", &mut r.lead);
        num("unclear", &mut r.unclear);
        num("gap", &mut r.gap);
        num("dying", &mut r.dying);
        num("strong", &mut r.strong);
        num("clock", &mut r.clock);
        r
    }

    /// Every bot worth the same: spare cores shared evenly, whatever the bots see (the
    /// comparison `replay --even` makes).
    pub fn blind(&self) -> Rules {
        Rules { sight: [0.0; 3], lost: 0.0, even: 0.0, unclear: 0.0, dying: 0.0, strong: 0.0, clock: 0.0, ..self.clone() }
    }

    /// A move's points, part by part. `rating` is the opponent's on the ladder, when known.
    pub fn points(&self, n: &Need, rating: Option<f64>) -> Points {
        let sight = if n.seen {
            match n.away {
                Some(d) if d <= self.near => self.sight[0],
                Some(d) if d <= self.mid => self.sight[1],
                _ => self.sight[2],
            }
        } else if n.lost.is_some_and(|t| t <= self.lost_ticks) {
            self.lost
        } else {
            0.0
        };
        let share = |x: f64| x.clamp(0.0, 1.0);
        let hp = match n.hp {
            Some([mine, theirs]) => {
                let ahead = (mine - theirs) as f64;
                self.even * if ahead <= 0.0 { 1.0 } else if self.lead > 0.0 { share(1.0 - ahead / self.lead) } else { 0.0 }
            }
            None => self.even,
        };
        let unclear = self.unclear * match n.gap {
            Some(g) if self.gap > 0.0 => share(1.0 - g / self.gap),
            Some(_) => 0.0,
            None => 1.0,
        };
        let dying = if n.hp.is_some_and(|h| h[0].min(h[1]) <= self.dying_hp) { self.dying } else { 0.0 };
        let strong = self.strong * rating.map(|r| share((r - self.ratings[0]) / (self.ratings[1] - self.ratings[0]))).unwrap_or(0.0);
        let clock = if n.asked_ms > 0.0 { self.clock * share(1.0 - n.cap_ms / n.asked_ms) } else { 0.0 };
        Points { sight, hp, unclear, dying, strong, clock }
    }

    /// What one more core is worth to a search that has `cores`.
    fn next_core(&self, cores: usize) -> f64 {
        match (self.gain.get(cores.wrapping_sub(1)), self.gain.get(cores)) {
            (Some(now), Some(then)) => then - now,
            _ => 0.0,
        }
    }

    /// Lines a second on `cores` cores against one.
    pub fn speed(&self, cores: usize) -> f64 {
        if cores == 0 {
            return 0.0;
        }
        self.gain.get(cores - 1).or(self.gain.last()).copied().unwrap_or(1.0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Points {
    pub sight: f64,
    pub hp: f64,
    pub unclear: f64,
    pub dying: f64,
    pub strong: f64,
    pub clock: f64,
}

impl Points {
    pub fn total(&self) -> f64 {
        self.sight + self.hp + self.unclear + self.dying + self.strong + self.clock
    }
    /// What the bot counts for when a core is handed out: never nothing, so a core nobody else
    /// wants goes to a bot without points too.
    fn weight(&self) -> f64 {
        10.0 + self.total()
    }
    pub fn to_json(&self) -> Value {
        let r = |x: f64| (x * 10.0).round() / 10.0;
        json!({ "sight": r(self.sight), "hp": r(self.hp), "unclear": r(self.unclear), "dying": r(self.dying), "strong": r(self.strong), "clock": r(self.clock) })
    }
}

/// What a bot tells the router (one JSON object a line).
#[derive(Clone, Debug, PartialEq)]
pub enum Say {
    /// `{"t":"hi","bot":"shock-trooper"}`: first
    Hi { bot: String },
    /// `{"t":"match","match":"g1","map":"pillars-21","opponent":"x"}`
    Match { id: String, map: String, opponent: String },
    /// `{"t":"think","n":7,"most":3, ...Need}`: a search starts, it can use up to `most` cores
    /// and ends `cap` ms from now; the answer carries the same `n`
    Think { n: u64, most: usize, need: Need },
    /// `{"t":"ponder","n":8,"most":3,"ms":1500}`: the turn is sent, and the bot thinks on
    /// while it waits for the next one, for at most `ms`
    Ponder { n: u64, most: usize, ms: f64 },
    /// `{"t":"rest","n":9}`: neither (stunned, or nothing to think about)
    Rest { n: u64 },
    /// `{"t":"over"}`: the match has ended
    Over,
}

impl Say {
    pub fn parse(v: &Value) -> Option<Say> {
        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("?").to_string();
        let n = v.get("n").and_then(Value::as_u64).unwrap_or(0);
        let most = v.get("most").and_then(Value::as_u64).unwrap_or(1).clamp(1, 64) as usize;
        Some(match v.get("t").and_then(Value::as_str)? {
            "hi" => Say::Hi { bot: text("bot") },
            "match" => Say::Match { id: text("match"), map: text("map"), opponent: text("opponent") },
            "think" => Say::Think { n, most, need: Need::from_json(v) },
            "ponder" => Say::Ponder { n, most, ms: v.get("ms").and_then(Value::as_f64).unwrap_or(0.0) },
            "rest" => Say::Rest { n },
            "over" => Say::Over,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Rest,
    Ponder,
    Think,
}

impl Doing {
    pub fn name(self) -> &'static str {
        match self {
            Doing::Rest => "rest",
            Doing::Ponder => "ponder",
            Doing::Think => "think",
        }
    }
}

/// An answer: the bot on connection `id` may use `cores` cores (its own among them) for what it
/// asked with number `n`, for `for_us` more at most.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grant {
    pub id: u64,
    pub n: u64,
    pub cores: usize,
    pub for_us: u64,
}

impl Grant {
    pub fn line(&self) -> String {
        format!("{{\"n\":{},\"cores\":{},\"ms\":{}}}\n", self.n, self.cores, self.for_us.div_ceil(1000))
    }
}

/// One move as it went, with the pondering after it: a line of the log, and what `replay` reads.
#[derive(Clone, Debug, Default)]
pub struct Moved {
    pub bot: String,
    pub match_id: String,
    pub map: String,
    pub opponent: String,
    pub rating: Option<f64>,
    pub need: Need,
    pub points: Points,
    pub most: usize,
    /// when it began (the router's clock), how long it thought, how long it pondered after
    pub at_us: u64,
    pub think_us: u64,
    pub ponder_us: u64,
    /// cores it got when it asked
    pub first: usize,
    /// cores times time, thinking and pondering; and lines against one core, times time
    pub core_us: u64,
    pub ponder_core_us: u64,
    pub work: f64,
    /// how often the number changed while it thought
    pub changes: u32,
    /// the others when it asked: name, what they were doing, points, cores
    pub others: Vec<(String, Doing, f64, usize)>,
}

impl Moved {
    pub fn cores(&self) -> f64 {
        self.core_us as f64 / self.think_us.max(1) as f64
    }
    /// `clock_ms`: what the router's clock 0 was in milliseconds since 1970.
    pub fn to_json(&self, clock_ms: i64) -> Value {
        let two = |x: f64| (x * 100.0).round() / 100.0;
        let ms = |us: u64| (us as f64 / 100.0).round() / 10.0;
        let mut o = json!({
            "ts": clock_ms + (self.at_us / 1000) as i64, "bot": self.bot, "match": self.match_id, "map": self.map, "opponent": self.opponent,
            "most": self.most, "points": two(self.points.total()), "parts": self.points.to_json(),
            "think_ms": ms(self.think_us), "ponder_ms": ms(self.ponder_us),
            "first": self.first, "cores": two(self.cores()), "changes": self.changes,
            "ponder_cores": two(self.ponder_core_us as f64 / self.ponder_us.max(1) as f64),
            "others": self.others.iter().map(|(b, d, p, c)| json!([b, d.name(), two(*p), c])).collect::<Vec<_>>(),
        });
        if let Some(r) = self.rating {
            o["rating"] = json!(r);
        }
        self.need.put(&mut o);
        o
    }
}

struct Bot {
    name: String,
    match_id: String,
    map: String,
    opponent: String,
    doing: Doing,
    n: u64,
    most: usize,
    points: Points,
    cores: usize,
    /// when what it asked for has to be over, whatever we hear
    until_us: u64,
    /// up to when its core time is counted
    counted_us: u64,
    moved: Option<Moved>,
}

/// How long after a move should have ended its cores are taken back without a word from the bot.
const GRACE_US: u64 = 100_000;

/// Who is doing what, and who has how many cores. Time is given by the caller, in microseconds
/// from any start, and must not run backwards.
pub struct Router {
    pub rules: Rules,
    /// opponents' ratings on the ladder
    pub ratings: HashMap<String, f64>,
    bots: BTreeMap<u64, Bot>,
    /// bots in a match that do not report to us: each keeps a core
    silent: usize,
    /// moves that are over, for the log
    pub done: Vec<Moved>,
}

impl Router {
    pub fn new(rules: Rules) -> Router {
        Router { rules, ratings: HashMap::new(), bots: BTreeMap::new(), silent: 0, done: Vec::new() }
    }

    /// Takes in what the bot on connection `id` says; the answers go out in the order given
    /// (cores taken back first).
    pub fn hear(&mut self, id: u64, say: Say, now: u64) -> Vec<Grant> {
        self.count(now);
        if let Say::Hi { bot } = say {
            self.bots.insert(id, Bot { name: bot, match_id: "?".into(), map: "?".into(), opponent: "?".into(), doing: Doing::Rest, n: 0, most: 1, points: Points::default(), cores: 0, until_us: 0, counted_us: now, moved: None });
            return Vec::new();
        }
        let others: Vec<(String, Doing, f64, usize)> = self.bots.iter().filter(|(k, b)| **k != id && b.doing != Doing::Rest).map(|(_, b)| (b.name.clone(), b.doing, b.points.total(), b.cores)).collect();
        let Some(b) = self.bots.get_mut(&id) else { return Vec::new() };
        let mut asked = false;
        match say {
            Say::Hi { .. } => {}
            Say::Match { id, map, opponent } => {
                self.done.extend(b.moved.take());
                (b.match_id, b.map, b.opponent) = (id, map, opponent);
                b.doing = Doing::Rest;
            }
            Say::Think { n, most, need } => {
                self.done.extend(b.moved.take());
                let rating = self.ratings.get(&b.opponent).copied();
                b.points = self.rules.points(&need, rating);
                b.until_us = now + (need.cap_ms.clamp(0.0, 10_000.0) * 1000.0) as u64 + GRACE_US;
                (b.doing, b.n, b.most, asked) = (Doing::Think, n, most, true);
                b.moved = Some(Moved { bot: b.name.clone(), match_id: b.match_id.clone(), map: b.map.clone(), opponent: b.opponent.clone(), rating, need, points: b.points, most, at_us: now, others, ..Default::default() });
            }
            Say::Ponder { n, most, ms } => {
                b.until_us = now + (ms.clamp(0.0, 10_000.0) * 1000.0) as u64 + GRACE_US;
                (b.doing, b.n, b.most, asked) = (Doing::Ponder, n, most, true);
            }
            Say::Rest { n } => (b.doing, b.n) = (Doing::Rest, n),
            Say::Over => {
                self.done.extend(b.moved.take());
                b.doing = Doing::Rest;
            }
        }
        let grants = self.share(now, asked.then_some(id));
        if let Some(b) = self.bots.get_mut(&id).filter(|b| b.doing == Doing::Think) {
            let cores = b.cores;
            if let Some(m) = b.moved.as_mut().filter(|m| m.at_us == now && m.first == 0) {
                (m.first, m.changes) = (cores, 0);
            }
        }
        grants
    }

    /// The bot's connection has closed: what it had is free.
    pub fn gone(&mut self, id: u64, now: u64) -> Vec<Grant> {
        self.count(now);
        let Some(b) = self.bots.remove(&id) else { return Vec::new() };
        self.done.extend(b.moved);
        self.share(now, None)
    }

    /// How many bots are in a match without reporting to us.
    pub fn set_silent(&mut self, silent: usize, now: u64) -> Vec<Grant> {
        if silent == self.silent {
            return Vec::new();
        }
        self.count(now);
        self.silent = silent;
        self.share(now, None)
    }

    pub fn set_rules(&mut self, rules: Rules, now: u64) -> Vec<Grant> {
        self.count(now);
        self.rules = rules;
        self.share(now, None)
    }

    /// When `expire` has something to do next.
    pub fn due(&self) -> Option<u64> {
        self.bots.values().filter(|b| b.doing != Doing::Rest).map(|b| b.until_us).min()
    }

    /// Bots whose move should be long over lose their cores (they hang, or their word was lost).
    pub fn expire(&mut self, now: u64) -> Vec<Grant> {
        if self.due().is_none_or(|d| d > now) {
            return Vec::new();
        }
        self.count(now);
        for b in self.bots.values_mut().filter(|b| b.doing != Doing::Rest && b.until_us <= now) {
            b.doing = Doing::Rest;
        }
        self.share(now, None)
    }

    /// Whether this bot has said hello.
    pub fn reports(&self, bot: &str) -> bool {
        self.bots.values().any(|b| b.name == bot)
    }

    /// Cores of the bot on connection `id` right now (0: it is not thinking).
    pub fn cores(&self, id: u64) -> usize {
        self.bots.get(&id).map(|b| b.cores).unwrap_or(0)
    }

    pub fn doing(&self, id: u64) -> Doing {
        self.bots.get(&id).map(|b| b.doing).unwrap_or(Doing::Rest)
    }

    pub fn to_json(&self) -> Value {
        json!({
            "fast": self.rules.fast, "silent_in_a_match": self.silent,
            "bots": self.bots.values().map(|b| json!({ "bot": b.name, "match": b.match_id, "opponent": b.opponent, "doing": b.doing.name(), "cores": b.cores, "points": (b.points.total() * 10.0).round() / 10.0 })).collect::<Vec<_>>(),
        })
    }

    /// Adds up the core time since the last change.
    fn count(&mut self, now: u64) {
        for b in self.bots.values_mut() {
            let us = now.saturating_sub(b.counted_us);
            b.counted_us = now;
            let Some(m) = b.moved.as_mut() else { continue };
            match b.doing {
                Doing::Think => {
                    m.think_us += us;
                    m.core_us += us * b.cores as u64;
                    m.work += us as f64 * self.rules.speed(b.cores);
                }
                Doing::Ponder => {
                    m.ponder_us += us;
                    m.ponder_core_us += us * b.cores as u64;
                }
                Doing::Rest => {}
            }
        }
    }

    /// Hands the cores out afresh. Everybody at work has one; each spare one goes to the bot it is
    /// worth most to (its points times what one more core adds to a search that has as many as it has),
    /// bots on the clock before bots that ponder. Answers `asker` and every bot
    /// whose number has changed.
    fn share(&mut self, now: u64, asker: Option<u64>) -> Vec<Grant> {
        let before: Vec<(u64, usize)> = self.bots.iter().map(|(k, b)| (*k, b.cores)).collect();
        let had = |id: u64| before.iter().find(|x| x.0 == id).map(|x| x.1).unwrap_or(0);
        let mut busy = self.silent;
        for b in self.bots.values_mut() {
            b.cores = (b.doing != Doing::Rest) as usize;
            busy += b.cores;
        }
        let mut spare = self.rules.fast.saturating_sub(busy);
        for class in [Doing::Think, Doing::Ponder] {
            while spare > 0 {
                let mut best: Option<(f64, usize, u64)> = None;
                for (id, b) in self.bots.iter().filter(|(_, b)| b.doing == class && b.cores < b.most) {
                    let worth = b.points.weight() * self.rules.next_core(b.cores);
                    // of two alike, the one that has the core keeps it
                    let better = match best {
                        None => worth > 0.0,
                        Some((w, h, _)) => worth > w + 1e-9 || (worth > w - 1e-9 && had(*id) > h),
                    };
                    if better {
                        best = Some((worth, had(*id), *id));
                    }
                }
                let Some((_, _, id)) = best else { break };
                self.bots.get_mut(&id).unwrap().cores += 1;
                spare -= 1;
            }
        }
        let mut out: Vec<Grant> = Vec::new();
        for (id, b) in self.bots.iter_mut() {
            let was = had(*id);
            if b.cores != was && b.doing == Doing::Think {
                if let Some(m) = b.moved.as_mut() {
                    m.changes += 1;
                }
            }
            // a bot at rest is told only if it had more than its own core
            let tell = Some(*id) == asker || (b.cores != was && (b.doing != Doing::Rest || was > 1));
            if tell {
                out.push(Grant { id: *id, n: b.n, cores: b.cores.max(1), for_us: b.until_us.saturating_sub(now) });
            }
        }
        out.sort_by_key(|g| g.cores > had(g.id));
        out
    }
}

#[cfg(test)]
mod tests;
