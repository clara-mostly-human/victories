//! The router for the machine's chip (`fleet chip`): how much of the GPU, the Neural Engine and the fast cores each bot's
//! search may use, from moment to moment.
//!
//! One search can fill the whole chip, and up to five bots search at once, each for about 450 ms a move, begun and ended
//! whenever its own match says so. A bot says at the start of each move what it sees
//! (`Need`), and begins at once. The router works out everybody's part and works it out again whenever
//! a move begins or ends, so a part can change in the middle of a move. A bot that asks alone gets everything.
//!
//! What hangs on a move is Mike's (2026-12-22), in points (`Rules::points`): an opponent within three tiles before
//! one out of sight, even or behind before twenty hp ahead, idle bots give their part up. The
//! smaller signals (the best two moves close together, a fighter about to die, a strong
//! opponent, a short clock) add up to less than any one of his rules decides.
//!
//! The parts then follow from the points alone (`plan`): each bot gets new lines for its move in proportion to them, whenever the move
//! began. So a bot that began while nobody else was on the clock gives way to one that comes later, and has what that one leaves
//! when its turn is sent. The lines that a search kept from the last move do not count: with them counted, a side that got its lines this
//! way lost to the same search with as many every move (45.0% +-6.8 over 182 games on columns, 2026-12-22). A bot that waits for its next
//! turn (`Doing::Ponder`) has only what those on the clock cannot use: on 58,282 recorded moves nothing was won by giving it more, not
//! even when the router knew how many of its lines the next turn would leave it.
//!
//! What it never does: no bot ever waits for an answer. A bot
//! that dies closes its socket and its part is free at once; one that hangs loses it when
//! its move should have ended; when the router dies every bot hands over all it can, as if there had never been one.
//!
//! - this file: the points and the sharing out, with no clock and no socket of their own, so tests
//!   and `replay` run exactly what the live router runs.
//! - `serve`: the process: a Unix socket (`data/run/chip.sock`), the log (`data/chip/`).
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
    /// lines the search has already as it begins, kept from the last move
    pub have: u64,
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
            have: v.get("have").and_then(Value::as_u64).unwrap_or(0),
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
        o["have"] = json!(self.have);
    }
}

/// What a bot may use: `victris_gpusearch::share::Part`, which says it in full (this crate does without that one).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    /// of the GPU's time, 0 to 1
    pub gpu: f64,
    /// size of its waves against a full one, 0 to 1; 1: nothing holds it up
    pub wave: f64,
    /// waves out at once
    pub out: u8,
    /// of every 8 batches of the Neural Engine
    pub ane: u8,
    /// threads that search, its own among them; 0: stand still
    pub cores: u8,
}

impl Part {
    /// What a bot takes when nobody tells it otherwise.
    pub const WHOLE: Part = Part { gpu: 1.0, wave: 1.0, out: 2, ane: 8, cores: 1 };
    const NONE: Part = Part { gpu: 0.0, wave: 0.0, out: 0, ane: 0, cores: 0 };

    /// Too little has changed to tell the bot.
    fn like(&self, o: &Part) -> bool {
        (self.out, self.ane, self.cores) == (o.out, o.ane, o.cores) && (self.gpu - o.gpu).abs() < 0.01 && (self.wave - o.wave).abs() < 0.02 && (self.wave >= 1.0) == (o.wave >= 1.0)
    }
    pub fn put(&self, o: &mut Value) {
        let r = |x: f64| (x * 10_000.0).round() / 10_000.0;
        (o["gpu"], o["wave"], o["out"], o["ane"], o["cores"]) = (json!(r(self.gpu)), json!(r(self.wave)), json!(self.out), json!(self.ane), json!(self.cores));
    }
    pub fn from_json(v: &Value) -> Option<Part> {
        let part = |k: &str| v.get(k).and_then(Value::as_f64).filter(|x| (0.0..=1.0).contains(x));
        let int = |k: &str| v.get(k).and_then(Value::as_u64).map(|x| x.min(64) as u8);
        Some(Part { gpu: part("gpu")?, wave: part("wave")?, out: int("out")?, ane: int("ane")?.min(8), cores: int("cores")? })
    }
}

/// How the chip is shared out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// by what hangs on each move and the lines each bot has (`plan`)
    Ranked,
    /// the same for everybody at work, what they wait for or not: what happens without a router
    Even,
    /// the same for everybody on the clock, nothing for who waits
    Clock,
}

/// The points and the machine: `"chip": { ... }` in `fleet/bots.json`.
#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    pub way: Way,
    /// fast cores the machine has (the M4: four)
    pub fast: usize,
    /// how much of the GPU one search can use by itself. 1: all of it. (What it cannot use goes to the others.)
    pub can: f64,
    /// lines a millisecond of a search that has the whole chip, until its own reports have shown it
    pub lines_ms: f64,
    /// how sharply points count: a move with twice the points (and ten, `Points::weight`) counts 2^tilt times as much
    pub tilt: f64,
    /// a bot on the clock never has less
    pub floor: f64,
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
            way: Way::Ranked,
            fast: 4,
            can: 1.0,
            lines_ms: 2000.0,
            tilt: 1.0,
            floor: 0.05,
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
        let Some(c) = file.get("chip") else { return r };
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
        match c.get("way").and_then(Value::as_str) {
            Some("even") => r.way = Way::Even,
            Some("clock") => r.way = Way::Clock,
            _ => {}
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
        for (k, x, least, most) in [("can", &mut r.can, 0.01, 1.0), ("lines_ms", &mut r.lines_ms, 0.001, 1e9), ("floor", &mut r.floor, 0.0, 1.0), ("tilt", &mut r.tilt, 0.0, 10.0)] {
            num(k, x);
            *x = x.clamp(least, most);
        }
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

    /// Everybody's part of the `whole` that there is for them, on `fast` cores.
    fn divide(&self, asks: &[Ask], whole: f64, fast: usize) -> Vec<f64> {
        let alike = |asks: &[Ask]| fill(&asks.iter().map(|a| Glass { weight: 1.0, base: 0.0, least: 0.0, most: a.can }).collect::<Vec<_>>(), whole);
        if self.way == Way::Even {
            return alike(asks);
        }
        let mut x = vec![0.0; asks.len()];
        let clock: Vec<usize> = (0..asks.len()).filter(|i| asks[*i].left.is_some()).collect();
        let on: Vec<Ask> = clock.iter().map(|i| asks[*i]).collect();
        for (i, y) in clock.iter().zip(if self.way == Way::Ranked { plan(&on, whole, self.floor) } else { alike(&on) }) {
            x[*i] = y;
        }
        // Who waits for the next turn has what those on the clock cannot use, by what hangs on that turn, while there is a core.
        let mut wait: Vec<usize> = (0..asks.len()).filter(|i| asks[*i].left.is_none()).collect();
        wait.sort_by(|a, b| asks[*b].weight.total_cmp(&asks[*a].weight));
        wait.truncate(fast.max(1).saturating_sub(clock.len()));
        let rest = whole - x.iter().sum::<f64>();
        if self.way == Way::Ranked && rest > 0.01 || clock.is_empty() {
            let glasses: Vec<Glass> = wait.iter().map(|i| Glass { weight: if self.way == Way::Ranked { asks[*i].weight } else { 1.0 }, base: 0.0, least: 0.0, most: asks[*i].can }).collect();
            for (i, y) in wait.iter().zip(fill(&glasses, rest)) {
                x[*i] = y;
            }
        }
        x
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
    /// What the bot counts for when the chip is shared out: never nothing.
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
    /// `{"t":"think","n":7,"most":1, ...Need}`: a search begins, it can use up to `most` cores
    /// and ends `cap` ms from now; the answer carries the same `n`. `can`: how much of the GPU it can use by itself, if it knows
    Think { n: u64, most: usize, can: Option<f64>, need: Need },
    /// `{"t":"ponder","n":8,"most":1,"ms":1500,"lines":900000}`: the turn is sent after so many new lines, and the
    /// bot searches on while it waits for the next one, for at most `ms`
    Ponder { n: u64, most: usize, ms: f64, lines: Option<u64> },
    /// `{"t":"rest","n":9}`: neither (stunned, or nothing to think about)
    Rest { n: u64, lines: Option<u64> },
    /// `{"t":"over"}`: the match has ended
    Over,
}

impl Say {
    pub fn parse(v: &Value) -> Option<Say> {
        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("?").to_string();
        let n = v.get("n").and_then(Value::as_u64).unwrap_or(0);
        let most = v.get("most").and_then(Value::as_u64).unwrap_or(1).clamp(1, 64) as usize;
        let part = |k: &str| v.get(k).and_then(Value::as_f64).filter(|x| *x > 0.0).map(|x| x.min(1.0));
        let lines = v.get("lines").and_then(Value::as_u64);
        Some(match v.get("t").and_then(Value::as_str)? {
            "hi" => Say::Hi { bot: text("bot") },
            "match" => Say::Match { id: text("match"), map: text("map"), opponent: text("opponent") },
            "think" => Say::Think { n, most, can: part("can"), need: Need::from_json(v) },
            "ponder" => Say::Ponder { n, most, ms: v.get("ms").and_then(Value::as_f64).unwrap_or(0.0), lines },
            "rest" => Say::Rest { n, lines },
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

/// An answer: what the bot on connection `id` may use for what it asked with number `n`, for `for_us` more at most.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grant {
    pub id: u64,
    pub n: u64,
    pub part: Part,
    pub for_us: u64,
}

impl Grant {
    pub fn line(&self) -> String {
        let mut o = json!({ "n": self.n, "ms": self.for_us.div_ceil(1000) });
        self.part.put(&mut o);
        format!("{o}\n")
    }
}

/// One move as it went, with the wait after it: a line of the log, and what `replay` reads.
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
    /// what was left of all the lines of the search before; none when it is not the next turn of the same match
    pub kept: Option<f64>,
    /// when it began (the router's clock), how long it thought, how long it searched on after its turn
    pub at_us: u64,
    pub think_us: u64,
    pub ponder_us: u64,
    /// its part of the chip when it asked, and its part times time, thinking and waiting
    pub first: f64,
    pub part_us: f64,
    pub ponder_part_us: f64,
    /// cores times time
    pub core_us: u64,
    /// new lines: as the router reckons, and as the bot said
    pub new: f64,
    pub lines: Option<u64>,
    /// how often its part changed while it thought
    pub changes: u32,
    /// the others when it asked: name, what they were doing, points, part
    pub others: Vec<(String, Doing, f64, f64)>,
}

impl Moved {
    /// Its part of the chip on average.
    pub fn part(&self) -> f64 {
        self.part_us / self.think_us.max(1) as f64
    }
    /// Lines when its turn was due, kept and new.
    pub fn total(&self) -> f64 {
        self.need.have as f64 + self.lines.map_or(self.new, |l| l as f64)
    }
    /// `clock_ms`: what the router's clock 0 was in milliseconds since 1970.
    pub fn to_json(&self, clock_ms: i64) -> Value {
        let two = |x: f64| (x * 100.0).round() / 100.0;
        let three = |x: f64| (x * 1000.0).round() / 1000.0;
        let ms = |us: u64| (us as f64 / 100.0).round() / 10.0;
        let mut o = json!({
            "ts": clock_ms + (self.at_us / 1000) as i64, "bot": self.bot, "match": self.match_id, "map": self.map, "opponent": self.opponent,
            "most": self.most, "points": two(self.points.total()), "parts": self.points.to_json(),
            "think_ms": ms(self.think_us), "ponder_ms": ms(self.ponder_us),
            "first": three(self.first), "part": three(self.part()), "changes": self.changes, "cores": two(self.core_us as f64 / self.think_us.max(1) as f64),
            "ponder_part": three(self.ponder_part_us / self.ponder_us.max(1) as f64), "reckoned": self.new.round(),
            "others": self.others.iter().map(|(b, d, p, x)| json!([b, d.name(), two(*p), three(*x)])).collect::<Vec<_>>(),
        });
        for (k, v) in [("rating", self.rating.map(|r| json!(r))), ("kept", self.kept.map(|k| json!(three(k)))), ("lines", self.lines.map(|l| json!(l)))] {
            if let Some(v) = v {
                o[k] = v;
            }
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
    can: Option<f64>,
    points: Points,
    /// its part of the chip, and how it is told
    x: f64,
    part: Part,
    /// when its turn is due
    end_us: u64,
    /// when what it asked for has to be over, whatever we hear
    until_us: u64,
    /// up to when its time is counted
    counted_us: u64,
    /// lines a microsecond with the whole chip, from its reports; none yet
    speed: Option<f64>,
    /// lines its search has, as far as we can reckon
    lines: f64,
    moved: Option<Moved>,
}

/// How long after a move should have ended its part is taken back without a word from the bot.
const GRACE_US: u64 = 100_000;

/// Who is doing what, and who has how much. Time is given by the caller, in microseconds
/// from any start, and must not run backwards.
pub struct Router {
    pub rules: Rules,
    /// opponents' ratings on the ladder
    pub ratings: HashMap<String, f64>,
    bots: BTreeMap<u64, Bot>,
    /// bots in a match that do not report to us: each takes what an equal part comes to, and a core
    silent: usize,
    /// moves that are over, for the log
    pub done: Vec<Moved>,
}

impl Router {
    pub fn new(rules: Rules) -> Router {
        Router { rules, ratings: HashMap::new(), bots: BTreeMap::new(), silent: 0, done: Vec::new() }
    }

    /// Takes in what the bot on connection `id` says; the answers go out in the order given
    /// (who loses something first).
    pub fn hear(&mut self, id: u64, say: Say, now: u64) -> Vec<Grant> {
        self.count(now);
        if let Say::Hi { bot } = say {
            self.bots.insert(
                id,
                Bot { name: bot, match_id: "?".into(), map: "?".into(), opponent: "?".into(), doing: Doing::Rest, n: 0, most: 1, can: None, points: Points::default(), x: 0.0, part: Part::NONE, end_us: 0, until_us: 0, counted_us: now, speed: None, lines: 0.0, moved: None },
            );
            return Vec::new();
        }
        let others: Vec<(String, Doing, f64, f64)> = self.bots.iter().filter(|(k, b)| **k != id && b.doing != Doing::Rest).map(|(_, b)| (b.name.clone(), b.doing, b.points.total(), b.x)).collect();
        let Some(b) = self.bots.get_mut(&id) else { return Vec::new() };
        let mut asked = false;
        match say {
            Say::Hi { .. } => {}
            Say::Match { id, map, opponent } => {
                self.done.extend(b.moved.take());
                (b.match_id, b.map, b.opponent) = (id, map, opponent);
                (b.doing, b.lines) = (Doing::Rest, 0.0);
            }
            Say::Think { n, most, can, need } => {
                b.told(None);
                let before = b.moved.take();
                let next = before.as_ref().is_some_and(|m| m.need.tick + 1 == need.tick && b.lines >= 1.0);
                let kept = next.then(|| (need.have as f64 / b.lines).min(1.0));
                self.done.extend(before);
                let rating = self.ratings.get(&b.opponent).copied();
                b.points = self.rules.points(&need, rating);
                b.end_us = now + (need.cap_ms.clamp(0.0, 10_000.0) * 1000.0) as u64;
                b.until_us = b.end_us + GRACE_US;
                (b.doing, b.n, b.most, b.can, asked) = (Doing::Think, n, most, can, true);
                b.lines = need.have as f64;
                b.moved = Some(Moved { bot: b.name.clone(), match_id: b.match_id.clone(), map: b.map.clone(), opponent: b.opponent.clone(), rating, need, points: b.points, most, kept, at_us: now, others, ..Default::default() });
            }
            Say::Ponder { n, most, ms, lines } => {
                b.told(lines);
                b.until_us = now + (ms.clamp(0.0, 10_000.0) * 1000.0) as u64 + GRACE_US;
                (b.doing, b.n, b.most, asked) = (Doing::Ponder, n, most, true);
            }
            Say::Rest { n, lines } => {
                b.told(lines);
                (b.doing, b.n) = (Doing::Rest, n);
            }
            Say::Over => {
                b.told(None);
                self.done.extend(b.moved.take());
                b.doing = Doing::Rest;
            }
        }
        let grants = self.share(now, asked.then_some(id));
        if let Some(b) = self.bots.get_mut(&id).filter(|b| b.doing == Doing::Think) {
            let x = b.x;
            if let Some(m) = b.moved.as_mut().filter(|m| m.at_us == now && m.first == 0.0) {
                (m.first, m.changes) = (x, 0);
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

    /// Bots whose move should be long over lose their part (they hang, or their word was lost).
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

    /// The part of the chip that the bot on connection `id` has right now, and how it was told.
    pub fn part(&self, id: u64) -> (f64, Part) {
        self.bots.get(&id).map_or((0.0, Part::NONE), |b| (b.x, b.part))
    }

    pub fn doing(&self, id: u64) -> Doing {
        self.bots.get(&id).map(|b| b.doing).unwrap_or(Doing::Rest)
    }

    pub fn to_json(&self) -> Value {
        json!({
            "fast": self.rules.fast, "silent_in_a_match": self.silent,
            "bots": self.bots.values().map(|b| {
                let mut o = json!({ "bot": b.name, "match": b.match_id, "opponent": b.opponent, "doing": b.doing.name(), "points": (b.points.total() * 10.0).round() / 10.0, "lines": b.lines.round(), "lines_ms_alone": b.speed.map(|s| (s * 1000.0).round()) });
                b.part.put(&mut o);
                o
            }).collect::<Vec<_>>(),
        })
    }

    /// Adds up the time, and the lines it should have made, since the last change.
    fn count(&mut self, now: u64) {
        for b in self.bots.values_mut() {
            let us = now.saturating_sub(b.counted_us);
            b.counted_us = now;
            let new = b.x * us as f64 * b.speed.unwrap_or(self.rules.lines_ms / 1000.0);
            let Some(m) = b.moved.as_mut() else { continue };
            match b.doing {
                Doing::Think => {
                    m.think_us += us;
                    m.part_us += us as f64 * b.x;
                    m.core_us += us * b.part.cores as u64;
                    m.new += new;
                    b.lines += new;
                }
                Doing::Ponder => {
                    m.ponder_us += us;
                    m.ponder_part_us += us as f64 * b.x;
                    b.lines += new;
                }
                Doing::Rest => {}
            }
        }
    }

    /// Shares the chip out afresh. Answers `asker` and every bot whose part has changed.
    fn share(&mut self, now: u64, asker: Option<u64>) -> Vec<Grant> {
        let ids: Vec<u64> = self.bots.iter().filter(|(_, b)| b.doing != Doing::Rest).map(|(id, _)| *id).collect();
        let r = &self.rules;
        let asks: Vec<Ask> = ids.iter().map(|id| {
            let b = &self.bots[id];
            Ask { left: (b.doing == Doing::Think).then(|| b.end_us.saturating_sub(now) as f64), weight: b.points.weight().powf(r.tilt), lines: b.moved.as_ref().map_or(0.0, |m| m.new), speed: b.speed.unwrap_or(r.lines_ms / 1000.0), can: b.can.unwrap_or(r.can) }
        }).collect();
        let whole = if ids.is_empty() { 1.0 } else { ids.len() as f64 / (ids.len() + self.silent) as f64 };
        let fast = r.fast.saturating_sub(self.silent);
        // (each search needs a core of its own to hand its waves over)
        let x = r.divide(&asks, whole, fast);
        let most: Vec<usize> = ids.iter().map(|id| self.bots[id].most).collect();
        let parts = parts(&asks, &x, &most, whole, fast);
        let mut out: Vec<(bool, Grant)> = Vec::new();
        for (id, b) in self.bots.iter_mut() {
            let (x, part) = ids.iter().position(|i| i == id).map_or((0.0, Part::NONE), |k| (x[k], parts[k]));
            let same = part.like(&b.part);
            let less = x < b.x;
            b.x = x;
            if Some(*id) != asker && same {
                continue;
            }
            if !same && b.doing == Doing::Think {
                if let Some(m) = b.moved.as_mut() {
                    m.changes += 1;
                }
            }
            b.part = part;
            // (a bot that rests is told nothing: it asks before it searches)
            if b.doing != Doing::Rest {
                out.push((less, Grant { id: *id, n: b.n, part, for_us: b.until_us.saturating_sub(now) }));
            }
        }
        out.sort_by_key(|(less, _)| !less);
        out.into_iter().map(|(_, g)| g).collect()
    }
}

impl Bot {
    /// Its move is over, after so many new lines if it says so.
    fn told(&mut self, lines: Option<u64>) {
        if self.doing != Doing::Think {
            return;
        }
        let Some(m) = self.moved.as_mut() else { return };
        if let Some(l) = lines {
            m.lines = Some(l);
            self.lines = m.need.have as f64 + l as f64;
            // (a move that had next to nothing of the chip shows nothing of its speed)
            if m.part_us > 10_000.0 && l > 0 {
                let seen = l as f64 / m.part_us;
                self.speed = Some(self.speed.map_or(seen, |s| 0.8 * s + 0.2 * seen));
            }
        }
    }
}

/// A bot at work.
#[derive(Clone, Copy, Debug)]
pub struct Ask {
    /// microseconds until its turn is due; none: it is sent, and the bot waits for the next one
    pub left: Option<f64>,
    pub weight: f64,
    /// new lines of its move so far, and lines a microsecond that the whole chip adds to them
    pub lines: f64,
    pub speed: f64,
    /// the most of the chip it can use
    pub can: f64,
}

/// One of the glasses that `fill` pours the chip into.
struct Glass {
    weight: f64,
    base: f64,
    least: f64,
    most: f64,
}

/// Parts x with the largest sum of weight times ln(base + x), each between its least and its most, that make `whole` together (or
/// all their most, when that is less).
fn fill(g: &[Glass], whole: f64) -> Vec<f64> {
    let at = |level: f64| -> Vec<f64> { g.iter().map(|g| (g.weight * level - g.base).clamp(g.least.min(g.most), g.most)).collect() };
    let (mut lo, mut hi) = (0.0, g.iter().map(|g| (g.most + g.base) / g.weight.max(1e-9)).fold(0.0, f64::max));
    if at(hi).iter().sum::<f64>() <= whole {
        return at(hi);
    }
    for _ in 0..50 {
        let mid = (lo + hi) / 2.0;
        if at(mid).iter().sum::<f64>() < whole { lo = mid } else { hi = mid }
    }
    at(hi)
}

/// The parts of bots on the clock, from now until the next turn is due. The time ahead is cut where a turn is due; in between the parts stay
/// as they are. They are chosen so that the sum of weight times the logarithm of the new lines each bot has when its own turn is
/// due is the largest, which gives everybody lines in proportion to its weight as far as time allows: each stretch in turn with the others as
/// they stand, until nothing moves any more.
pub fn plan(asks: &[Ask], whole: f64, floor: f64) -> Vec<f64> {
    let n = asks.len();
    // (a turn that is due as good as now counts as due in 2 ms, and less than that is no stretch of its own)
    let left: Vec<f64> = asks.iter().map(|a| a.left.unwrap_or(0.0).max(2000.0)).collect();
    let mut dues = left.clone();
    dues.sort_by(f64::total_cmp);
    let mut stretches: Vec<(f64, f64)> = Vec::new();
    let mut from = 0.0;
    for d in dues {
        if d - from >= 2000.0 {
            stretches.push((from, d));
            from = d;
        }
    }
    let least = floor.min(whole / n.max(1) as f64);
    let mut x = vec![vec![0.0f64; n]; stretches.len()];
    for _ in 0..8 {
        let mut moved = 0.0f64;
        for k in 0..stretches.len() {
            let (from, to) = stretches[k];
            let glasses: Vec<Glass> = (0..n).map(|i| {
                let a = &asks[i];
                if left[i] < (from + to) / 2.0 {
                    return Glass { weight: a.weight, base: 0.0, least: 0.0, most: 0.0 };
                }
                let others: f64 = (0..stretches.len()).filter(|j| *j != k).map(|j| x[j][i] * (stretches[j].1 - stretches[j].0)).sum();
                Glass { weight: a.weight, base: (a.lines.max(1000.0) + a.speed * others) / (a.speed * (to - from)).max(1e-9), least, most: a.can }
            }).collect();
            for (i, y) in fill(&glasses, whole).into_iter().enumerate() {
                moved = moved.max((x[k][i] - y).abs());
                x[k][i] = y;
            }
        }
        if moved < 0.002 {
            break;
        }
    }
    x.into_iter().next().unwrap_or_default()
}

/// The parts `x` as the searches are told: on the GPU by the size and number of waves, on the Neural Engine in eighths, on the
/// fast cores in threads.
fn parts(asks: &[Ask], x: &[f64], most: &[usize], whole: f64, fast: usize) -> Vec<Part> {
    let n = x.len();
    let all: f64 = x.iter().sum();
    let top = x.iter().copied().fold(0.0, f64::max);
    // The GPU has room for all that they can hand over.
    let room = all < whole - 1e-6 || n == 1;
    // One has more than twice as much as any other: with two waves out it keeps the GPU at work by itself, and
    // in every round of the queue it has two turns.
    let ahead = x.iter().filter(|x| **x > top / 2.0).count() == 1;
    let mut parts: Vec<Part> = (0..n).map(|i| {
        if x[i] <= 0.0 {
            return Part::NONE;
        }
        let first = room || x[i] >= top - 1e-6 || x[i] >= asks[i].can - 1e-6;
        // (a whole wave means that nothing holds the search up, so nobody else has one)
        let wave = if first { 1.0 } else { ((if ahead { 2.0 } else { 1.0 }) * x[i] / top).min(0.99) };
        Part { gpu: if room { 1.0 } else { x[i] }, wave, out: if room || first && ahead { 2 } else { 1 }, ane: 0, cores: 1 }
    }).collect();
    // Eighths of the Neural Engine: whole ones first, then to who has the most left over. (With room for all, all of it to each.)
    if room {
        parts.iter_mut().filter(|p| p.cores > 0).for_each(|p| p.ane = 8);
    } else {
        let due: Vec<f64> = x.iter().map(|x| 8.0 * x / all.max(1e-9)).collect();
        for i in 0..n {
            parts[i].ane = due[i] as u8;
        }
        let mut order: Vec<usize> = (0..n).filter(|i| x[*i] > 0.0).collect();
        order.sort_by(|a, b| (due[*b] - due[*b].floor()).total_cmp(&(due[*a] - due[*a].floor())));
        let mut spare = 8 - parts.iter().map(|p| p.ane).sum::<u8>().min(8);
        for i in order {
            if spare > 0 {
                parts[i].ane += 1;
                spare -= 1;
            }
        }
    }
    // Fast cores: everybody at work has one; what is spare goes where there is the most for each core.
    for _ in parts.iter().filter(|p| p.cores > 0).count()..fast {
        let Some(i) = (0..n).filter(|i| parts[*i].cores > 0 && (parts[*i].cores as usize) < most[*i]).max_by(|a, b| (x[*a] / parts[*a].cores as f64).total_cmp(&(x[*b] / parts[*b].cores as f64))) else { break };
        parts[i].cores += 1;
    }
    parts
}

#[cfg(test)]
mod tests;
