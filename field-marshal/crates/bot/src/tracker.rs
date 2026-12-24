//! The state tracker: a full engine `State` kept in step with the server's match from
//! what one fighter is told each tick.
//!
//! The bot knows the whole starting position (`hello` carries the seed), its own turns, and
//! each tick's observation. The opponent's turn is not sent, but when the opponent is in
//! view its step, dash and attack can be worked out: the tracker tries each turn the
//! opponent could have played, runs the exact engine, and keeps the one whose predicted
//! observation equals the real one. That comparison is the live prediction check: any
//! tick where no candidate reproduces the observation is counted and logged.
//!
//! What stays hidden even in view is the opponent's step and weapon cooldowns; the tracker
//! infers them from what it saw the opponent do. Out of view, it keeps the set of tiles the
//! opponent could have reached.

use serde_json::{json, Value};
use victris_engine::geom::{add, chebyshev, DIR_VEC, P};
use victris_engine::observe::{as_tile, can_see, ProjectileView, View};
use victris_engine::rules::AttackKind;
use victris_engine::state::{Area, FState, Pad, Projectile, Since, State, EMPTY_AREA, EMPTY_PROJECTILE, MAX_AREAS, MAX_PROJECTILES, NO_BUFF};
use victris_engine::step::UNLIMITED_TRAVEL;
use victris_engine::turn::{AttackIn, RawTurn, TargetIn};
use victris_engine::{shipped, Engine, MapData, Rules};

use crate::policy::Playbook;

/// How one observation fitted the tracker's prediction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sync {
    /// first observation of a match (or after a gap): the belief was set up from it
    Start,
    /// an opponent turn was found that reproduces the observation exactly
    Exact,
    /// reproduced only after dropping an assumption about the opponent's hidden cooldowns
    Relaxed,
    /// the opponent came into view; its visible state was taken from the observation
    Reacquired,
    /// the opponent is out of view and the rest of the observation was predicted exactly
    Unseen,
    /// the opponent is out of view and something visible had to be corrected
    UnseenCorrected,
    /// the opponent was in view and no candidate reproduced the observation
    Mismatch,
}

impl Sync {
    pub fn name(&self) -> &'static str {
        match self {
            Sync::Start => "start",
            Sync::Exact => "exact",
            Sync::Relaxed => "relaxed",
            Sync::Reacquired => "reacquired",
            Sync::Unseen => "unseen",
            Sync::UnseenCorrected => "unseen_corrected",
            Sync::Mismatch => "mismatch",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct TrackStats {
    pub ticks: u32,
    pub exact: u32,
    pub relaxed: u32,
    pub reacquired: u32,
    pub unseen: u32,
    pub unseen_corrected: u32,
    pub mismatch: u32,
}

impl TrackStats {
    fn count(&mut self, s: &Sync) {
        self.ticks += 1;
        match s {
            Sync::Start => {}
            Sync::Exact => self.exact += 1,
            Sync::Relaxed => self.relaxed += 1,
            Sync::Reacquired => self.reacquired += 1,
            Sync::Unseen => self.unseen += 1,
            Sync::UnseenCorrected => self.unseen_corrected += 1,
            Sync::Mismatch => self.mismatch += 1,
        }
    }
    pub fn to_json(&self) -> Value {
        json!({
            "ticks": self.ticks, "exact": self.exact, "relaxed": self.relaxed, "reacquired": self.reacquired,
            "unseen": self.unseen, "unseen_corrected": self.unseen_corrected, "mismatch": self.mismatch,
        })
    }
}

#[derive(Clone)]
pub struct Tracker {
    pub engine: Engine,
    /// our fighter index (0 or 1)
    pub me: usize,
    pub seed: i64,
    spawns_known: bool,
    /// the state before the tick we are about to reply to; `None` until the first observation
    pub belief: Option<State>,
    /// is the opponent in view in the latest observation
    pub enemy_visible: bool,
    /// when and where the opponent was last seen
    pub enemy_last_seen: Option<(i32, P)>,
    /// the belief was started at tick 0 from the map's spawns: until the opponent is first seen,
    /// where it can be follows from a tile we know
    pub from_spawn: bool,
    /// tiles the opponent could be on, by tile index (`y * w + x`)
    pub possible: Vec<bool>,
    /// ids of the opponent's shots that have been in view (see `shot_origin`)
    shots_seen: Vec<u32>,
    /// A shot of the opponent's that comes into view while it is out of sight carries the tile
    /// it was fired from: hold the opponent to the tiles it can have stepped to since, and take
    /// its gun as fired. Playbook `track_shot_origin` (off by default), or `VICTRIS_SHOT_FIX`
    /// in the environment for the measuring tools.
    pub shot_origin: bool,
    /// An opponent that steps into view and fires in the same tick: we are told of its attack, but its shot (or blast)
    /// can lie on a tile we don't see, behind a pillar. Without this only what lies in view is taken over, and the hit
    /// comes as a surprise. Playbook `track_heard_shot` (off by default).
    pub heard_shot: bool,
    /// Where each fighter can be as far as the other knows, tick by tick (`crate::dark`). None: off.
    pub dark: Option<victris_engine::unseen::Unseen<'static>>,
    /// Works out what the opponent did out of our sight from what is shown afterwards
    /// (`work_out`): its weapons' and its step's timers, and the pads it took. For a bot that
    /// looks positions up, which has to have them right. Playbook `track_unseen` (off by default).
    pub unseen_deeds: bool,
    /// What an opponent out of sight can have taken: a pad we see empty and did not take was its doing, and tells what
    /// it got; every guess of the search carries its own hp and pads (`policy::pv_guess_decide`). Without it a hidden
    /// opponent has the hp it was last seen with, whatever pad it walks onto. With `unseen_deeds`. Playbook `track_healing`.
    pub healing: bool,
    /// (`healing`) the damage of ours it was told to have taken this tick
    pub told_hurt: i32,
    /// (`unseen_deeds`) the opponent's hp when last seen (full until it has been), less the damage we were told of since
    known_hp: i32,
    /// (`unseen_deeds`) it came into view this tick and nothing shows whether by a step of its own
    maybe_stepped: bool,
    pub stats: TrackStats,
    /// which parts of the prediction were wrong at the last mismatch, for the log
    pub last_mismatch: Option<String>,
    /// damage dealt so far by each fighter, counted from events
    dealt: [i32; 2],
    /// dashes we have seen the opponent make in this match
    pub enemy_dashes: u32,
    /// our own estimate of match budget spent, in ms: think time plus a network allowance
    /// per tick. The server charges both; this keeps long thinks from exhausting the match.
    spent_ms: std::cell::Cell<u64>,
    /// the server's own figure for the match budget left, in ms, when the session passes it on
    budget_left_ms: std::cell::Cell<Option<u64>>,
    /// how long the frame being decided waited before its decision started, in ms; u64::MAX
    /// when a newer observation already waits behind it (the ladder has moved on: answer at once)
    frame_wait_ms: std::cell::Cell<u64>,
    /// what a turn costs on top of thinking, in ms, on average (`TRIPS`)
    trip_ms: std::cell::Cell<f64>,
    /// the worst network time (charge minus think) of the match's last few turns, in ms;
    /// 0 when not known yet
    wire_worst_ms: std::cell::Cell<u64>,
    /// the cap the network set on the current decision when it was the binding one, else 0
    pub net_cap_ms: std::cell::Cell<u64>,
}

/// What a reply is taken to cost on top of thinking, network and server handling, until the match has shown its own.
const TRIP_MS: f64 = 125.0;
/// ... which is the average of about so many turns.
const TRIPS: f64 = 64.0;
/// Budget kept in hand until the last tick. The rest is planned for: what every tick to come costs on top of thinking is held back, and the cap goes down
/// as the connection gets slower. (The clocks of 5,810 ladder games, one after another as games of 600 ticks: 15 of 896 ran out, and with 25 s and
/// `TRIP_MS` throughout 21, but at tick 480 a turn had 234 ms then and has 399 now. Nearly a third of the games go past tick 400, one in 700 past 550.)
const BUDGET_RESERVE_MS: u64 = 5_000;
/// think plus the worst recent network time stays under this (the ladder's limit is 1000 ms)
const NET_LIMIT_MS: u64 = 900;
/// ... but the search always gets at least this much
const NET_FLOOR_MS: u64 = 100;

/// Which parts of a predicted view differ from the real one, with both values.
fn view_diff(ours: &View, theirs: &View) -> Vec<String> {
    let mut out = Vec::new();
    macro_rules! part {
        ($name:literal, $field:ident) => {
            if ours.$field != theirs.$field {
                out.push(format!("{} predicted {:?} got {:?}", $name, ours.$field, theirs.$field));
            }
        };
    }
    part!("self", me);
    part!("enemy", enemy);
    part!("projectiles", projectiles);
    part!("areas", areas);
    part!("pickups", pickups);
    part!("moves", moves);
    part!("dashes", dashes);
    part!("zone", zone_radius);
    part!("next_shrink", next_shrink);
    if ours.danger != theirs.danger {
        out.push("danger differs".to_string());
    }
    out
}

/// Builds the engine for a match from `hello`.
pub fn engine_from_hello(hello: &Value) -> Result<(Engine, bool), String> {
    let rules = Rules::from_json(hello.get("rules").ok_or("hello: rules missing")?)?;
    let tiles = hello.get("map").ok_or("hello: map missing")?;
    let name = hello.get("map_name").and_then(Value::as_str).unwrap_or("unknown");
    let mut pads: Vec<&Value> = hello.get("pickups").and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default();
    pads.sort_by_key(|p| p.get("id").and_then(Value::as_i64).unwrap_or(0));
    let pickups: Vec<Value> = pads.iter().map(|p| json!({ "pos": p.get("pos"), "kind": p.get("kind") })).collect();

    // `hello` does not carry the spawns. For a shipped map they are known; otherwise use
    // placeholders and let the first observation set the fighters.
    let mut spawns: Option<Value> = None;
    for raw in shipped::MAPS_JSON {
        let m: Value = serde_json::from_str(raw).unwrap();
        if m.get("tiles") == Some(tiles) {
            spawns = m.get("spawns").cloned();
        }
    }
    let known = spawns.is_some();
    let probe = MapData::from_json(&json!({ "name": name, "tiles": tiles, "spawns": spawns.clone().unwrap_or(json!([[0, 0], [1, 0]])), "pickups": [] }));
    let spawns = match (spawns, probe) {
        (Some(s), _) => s,
        (None, Ok(m)) => {
            let two: Vec<P> = m.floor_tiles().take(2).collect();
            json!(two)
        }
        (None, Err(_)) => {
            // The placeholder spawns hit a wall: find floor tiles the slow way.
            let rows: Vec<&str> = tiles.as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
            let mut two = Vec::new();
            for (y, row) in rows.iter().enumerate() {
                for (x, c) in row.bytes().enumerate() {
                    if c == b'.' && two.len() < 2 {
                        two.push([x as i32, y as i32]);
                    }
                }
            }
            json!(two)
        }
    };
    let map = MapData::from_json(&json!({ "name": name, "tiles": tiles, "spawns": spawns, "pickups": pickups }))?;
    Ok((Engine::new(rules, map)?, known))
}

/// How long ago a shot that has met a wall is looked for at most (`fired_from`): longer than one flies.
const TURNED_TICKS: i32 = 24;

/// The tiles from which a shot that has met a wall can have been fired, each with the ticks since (1: in the
/// tick just played), at most `most`: after a wall a shot names the tile it turned at, but fired from any of
/// these it is, by the rules, just where this one is now.
fn fired_from(e: &Engine, me: P, shot: &ProjectileView, most: i32) -> Vec<(P, i32)> {
    let d = [shot.target[0] - shot.origin[0], shot.target[1] - shot.origin[1]];
    let long = d[0].abs().max(d[1].abs());
    let mut found = Vec::new();
    if long == 0 {
        return found;
    }
    for flip in [[-1, 1], [1, -1], [-1, -1]] {
        let way = [flip[0] * d[0], flip[1] * d[1]];
        for from in e.map.floor_tiles() {
            // (only tiles whose line passes by the tile it turned at, not further off than it can have flown)
            let to = [shot.origin[0] - from[0], shot.origin[1] - from[1]];
            let off = (to[0] * way[1] - to[1] * way[0]).abs();
            if from == me || off > 2 * long || to[0] * way[0] + to[1] * way[1] < 0 || chebyshev(from, shot.origin) > shot.speed * most {
                continue;
            }
            let mut s = e.new_match(1);
            (s.tick, s.fighters[0].pos, s.fighters[1].pos) = (1, from, me);
            let turn = RawTurn { attack: AttackIn::Named { attack: shot.attack, target: TargetIn::Tile([from[0] + way[0], from[1] + way[1]]) }, ..RawTurn::IDLE };
            e.step(&mut s, &[turn, RawTurn::IDLE]);
            for age in 1..=most {
                let Some(q) = s.projectiles().iter().find(|q| q.owner == 0) else { break };
                if (q.origin, q.target, q.exact_pos, q.bounces_left) == (shot.origin, shot.target, shot.exact_pos, shot.bounces_left) {
                    found.push((from, age));
                }
                e.step(&mut s, &[RawTurn::IDLE; 2]);
            }
        }
    }
    found
}

/// `VICTRIS_SHOT_FIX` in the environment turns `Tracker::shot_origin` on for every tracker.
fn shot_fix() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("VICTRIS_SHOT_FIX").is_ok())
}

impl Tracker {
    pub fn new(hello: &Value) -> Result<Tracker, String> {
        let (engine, spawns_known) = engine_from_hello(hello)?;
        let id = hello.get("bot_id").and_then(Value::as_i64).ok_or("hello: bot_id missing")?;
        if !(1..=2).contains(&id) {
            return Err(format!("hello: bot_id {id} is not 1 or 2"));
        }
        let (n, full_hp) = ((engine.map.w * engine.map.h) as usize, engine.rules.max_hp);
        Ok(Tracker {
            engine,
            me: (id - 1) as usize,
            seed: hello.get("seed_public").and_then(Value::as_i64).unwrap_or(0),
            spawns_known,
            belief: None,
            enemy_visible: false,
            enemy_last_seen: None,
            from_spawn: false,
            possible: vec![false; n],
            shots_seen: Vec::new(),
            shot_origin: shot_fix(),
            heard_shot: false,
            dark: None,
            unseen_deeds: false,
            healing: false,
            told_hurt: 0,
            known_hp: full_hp,
            maybe_stepped: false,
            stats: TrackStats::default(),
            last_mismatch: None,
            dealt: [0, 0],
            enemy_dashes: 0,
            spent_ms: std::cell::Cell::new(0),
            budget_left_ms: std::cell::Cell::new(None),
            frame_wait_ms: std::cell::Cell::new(0),
            trip_ms: std::cell::Cell::new(TRIP_MS),
            wire_worst_ms: std::cell::Cell::new(0),
            net_cap_ms: std::cell::Cell::new(0),
        })
    }

    /// The tracker a match with this playbook has (its settings for the map: `Playbook::on_map`).
    pub fn with(mut self, pb: &Playbook) -> Tracker {
        self.shot_origin |= pb.track_shot_origin;
        self.heard_shot = pb.track_heard_shot;
        self.unseen_deeds = pb.track_unseen;
        self.healing = pb.track_healing;
        self.dark = crate::dark::begin(pb, &self.engine);
        self
    }

    /// A tracker for a match run in-process (the arena), where the engine is already built.
    pub fn for_engine(engine: Engine, me: usize, seed: i64) -> Tracker {
        let (n, full_hp) = ((engine.map.w * engine.map.h) as usize, engine.rules.max_hp);
        Tracker {
            engine,
            me,
            seed,
            spawns_known: true,
            belief: None,
            enemy_visible: false,
            enemy_last_seen: None,
            from_spawn: false,
            possible: vec![false; n],
            shots_seen: Vec::new(),
            shot_origin: shot_fix(),
            heard_shot: false,
            dark: None,
            unseen_deeds: false,
            healing: false,
            told_hurt: 0,
            known_hp: full_hp,
            maybe_stepped: false,
            stats: TrackStats::default(),
            last_mismatch: None,
            dealt: [0, 0],
            enemy_dashes: 0,
            spent_ms: std::cell::Cell::new(0),
            budget_left_ms: std::cell::Cell::new(None),
            frame_wait_ms: std::cell::Cell::new(0),
            trip_ms: std::cell::Cell::new(TRIP_MS),
            wire_worst_ms: std::cell::Cell::new(0),
            net_cap_ms: std::cell::Cell::new(0),
        }
    }

    #[inline]
    fn idx(&self, p: P) -> usize {
        (p[1] * self.engine.map.w + p[0]) as usize
    }

    /// Records one decision's think time against the match budget.
    pub fn charge_think(&self, took: std::time::Duration) {
        self.spent_ms.set(self.spent_ms.get() + took.as_millis() as u64 + TRIP_MS as u64);
    }

    /// Takes the server's `budget_ms_left` from the latest observation, so the think cap
    /// follows what the server really charges.
    pub fn note_budget_left(&self, ms: i64) {
        self.budget_left_ms.set(Some(ms.max(0) as u64));
    }

    /// How long the frame about to be decided has waited (see `frame_wait_ms`).
    pub fn note_frame_wait(&self, ms: u64) {
        self.frame_wait_ms.set(ms);
        self.net_cap_ms.set(0);
    }

    /// The last turn cost so much on top of the time we held it.
    pub fn note_trip(&self, ms: u32) {
        self.trip_ms.set(self.trip_ms.get() + (ms as f64 - self.trip_ms.get()) / TRIPS);
    }

    /// The worst network time of the last few turns (see `wire_worst_ms`).
    pub fn note_wire_worst(&self, ms: u64) {
        self.wire_worst_ms.set(ms);
    }

    /// The think cap for this tick: the playbook's, cut down when the match budget could
    /// not sustain it for the ticks that may remain.
    pub fn think_cap_ms(&self, wanted: u64) -> u64 {
        let rules = &self.engine.rules;
        let budget = rules.limits.match_budget_ms.max(0) as u64;
        // The server's figure when we have it: on a slow connection it charges far more a
        // tick than our own estimate allows for.
        let left = self.budget_left_ms.get().unwrap_or_else(|| budget.saturating_sub(self.spent_ms.get())).saturating_sub(BUDGET_RESERVE_MS);
        let tick = self.belief.map(|s| s.tick).unwrap_or(0).max(0);
        let ticks_left = (rules.max_ticks - tick).max(1) as u64;
        let sustainable = (left as f64 / ticks_left as f64 - self.trip_ms.get()).max(0.0);
        // Most games end long before the tick limit, so allow double the sustainable rate,
        // but never more than the tick deadline can carry.
        let per_tick_limit = (rules.limits.tick_ms.max(0) as u64).saturating_sub(400);
        let mut cap = wanted.min((sustainable * 2.0) as u64).min(per_tick_limit);
        // On a bad network spell the think leaves room for the worst recent trip, so the
        // answer still lands inside the ladder's second; it comes back by itself once the
        // trips are short again (2026-11-23: wire p99 up to 544 ms lost turns at 450 ms).
        let w = self.wire_worst_ms.get();
        if w > 0 {
            let net = NET_LIMIT_MS.saturating_sub(w).max(NET_FLOOR_MS);
            if net < cap {
                cap = net;
                self.net_cap_ms.set(net);
            }
        }
        // A frame that waited behind another (a burst after a stall on the connection) gets
        // what is left of the think time, at least 20 ms so the search still runs; one with a
        // newer observation behind it gets none: the ladder has moved past it (2026-11-22).
        match self.frame_wait_ms.get() {
            0 => cap,
            u64::MAX => 0,
            w => cap.saturating_sub(w).max(cap.min(20)),
        }
    }

    pub fn my_id(&self) -> i64 {
        self.me as i64 + 1
    }
    pub fn enemy_id(&self) -> i64 {
        2 - self.me as i64
    }

    /// Takes in the observation for a tick. `my_prev` is the turn we sent for the previous
    /// tick, `events` the observation's event list. Returns how well it was predicted.
    pub fn observe(&mut self, view: &View, events: &[Value], my_prev: Option<RawTurn>) -> Sync {
        let before = (self.belief, self.enemy_visible, self.enemy_last_seen);
        if let Some(d) = self.dark.as_mut() {
            d.told(view);
        }
        let sync = self.observe_inner(view, events, my_prev);
        if self.unseen_deeds {
            self.work_out(view, events, before);
        }
        // when it last saw the other and each pad, for the network's inputs
        let mut since = before.0.map_or(Since::new(self.me), |b| b.since);
        since.look(&self.engine.rules, &self.engine.map, view.tick, view.me.pos, view.enemy.as_ref().map(|x| x.pos));
        if let Some(b) = self.belief.as_mut() {
            b.since = Since { who: self.me as u8, ..since };
        }
        self.stats.count(&sync);
        let their_id = self.enemy_id();
        self.enemy_dashes += events
            .iter()
            .filter(|e| e.get("kind").and_then(Value::as_str) == Some("dash") && e.get("fighter").and_then(Value::as_i64) == Some(their_id))
            .count() as u32;
        // Every hit involves us as attacker or target, so we are told about all of them:
        // the damage each fighter has dealt is known exactly, whatever was out of view.
        if sync == Sync::Start {
            if let Some(s) = &self.belief {
                self.dealt = [s.fighters[0].damage_dealt, s.fighters[1].damage_dealt];
            }
        } else {
            for e in events {
                let kind = e.get("kind").and_then(Value::as_str).unwrap_or("");
                if kind == "hit" || kind == "wall_slam" {
                    let a = e.get("attacker").and_then(Value::as_i64).unwrap_or(0);
                    let d = e.get("damage").and_then(Value::as_i64).unwrap_or(0) as i32;
                    if (1..=2).contains(&a) && e.get("target").and_then(Value::as_i64) != Some(a) {
                        self.dealt[(a - 1) as usize] += d;
                    }
                }
            }
            if let Some(s) = self.belief.as_mut() {
                s.fighters[0].damage_dealt = self.dealt[0];
                s.fighters[1].damage_dealt = self.dealt[1];
            }
        }
        self.enemy_visible = view.enemy.is_some();
        if let Some(e) = &view.enemy {
            self.enemy_last_seen = Some((view.tick, e.pos));
        }
        self.update_possible(view, events);
        sync
    }

    fn observe_inner(&mut self, view: &View, events: &[Value], my_prev: Option<RawTurn>) -> Sync {
        let me = self.me;
        let prev = match self.belief {
            Some(s) if s.tick + 1 == view.tick && s.result.is_none() => s,
            Some(s) if s.tick == view.tick => {
                // The same tick again (a resend after a reconnect): nothing new to learn.
                let _ = s;
                return Sync::Start;
            }
            _ => {
                self.start_from(view);
                return Sync::Start;
            }
        };

        // What the server actually played for us: our turn, or idle if it refused the message.
        let refused = events.iter().any(|e| {
            e.get("kind").and_then(Value::as_str) == Some("rejected")
                && e.get("fighter").and_then(Value::as_i64) == Some(self.my_id())
                && e.get("part").and_then(Value::as_str) == Some("(message)")
        });
        let mine = if refused { RawTurn::IDLE } else { my_prev.unwrap_or(RawTurn::IDLE) };

        // What the opponent was seen doing.
        let enemy_event = |kind: &str| {
            events.iter().find(|e| {
                e.get("kind").and_then(Value::as_str) == Some(kind) && e.get("fighter").and_then(Value::as_i64) == Some(self.enemy_id())
            })
        };
        let attack = enemy_event("attack").and_then(|e| {
            let a = self.engine.rules.attack_index(e.get("attack")?.as_str()?)?;
            Some((a, as_tile(e.get("target"))?))
        });
        let dashed = enemy_event("dash").is_some();
        let with_attack = |t: RawTurn| match attack {
            Some((a, target)) => {
                if self.engine.rules.attacks[a as usize].is_burst() {
                    t.with_burst(a)
                } else {
                    t.with_attack(a, target)
                }
            }
            None => t,
        };
        let mut candidates: Vec<RawTurn> = Vec::with_capacity(9);
        if dashed {
            candidates.extend((0..8u8).map(|d| with_attack(RawTurn::dash(d))));
        } else {
            candidates.push(with_attack(RawTurn::IDLE));
            candidates.extend((0..8u8).map(|d| with_attack(RawTurn::step(d))));
        }
        // Shots and areas share one id counter, and an opponent firing out of view moves it
        // without our knowing. Any spawn we are told about this tick says where it stood.
        let mut prev = prev;
        let first_new = events
            .iter()
            .filter_map(|e| match e.get("kind").and_then(Value::as_str) {
                Some("projectile_spawn") => e.get("projectile").and_then(Value::as_u64),
                Some("area_spawn") => e.get("area").and_then(Value::as_u64),
                _ => None,
            })
            .min();
        if let Some(id) = first_new {
            prev.next_projectile_id = id as u32;
        }
        // A pad now in view that was emptied before last tick (out of our sight) was already
        // empty when the tick began. Knowing that matters: otherwise a fighter stepping onto
        // it would be predicted to pick something up.
        if let Some(pr) = self.engine.rules.pickups.as_ref() {
            for p in &view.pickups {
                let respawn = match p.kind {
                    victris_engine::map::PadKind::Health => pr.health.map(|h| h.respawn),
                    victris_engine::map::PadKind::Power => pr.power.map(|h| h.respawn),
                };
                let taken_last_tick = respawn.map(|r| p.ready_in == r - 1).unwrap_or(false);
                if p.ready_in > 0 && !taken_last_tick {
                    let pad = &mut prev.pads[(p.id - 1) as usize];
                    pad.available = false;
                    pad.respawn_tick = view.tick + p.ready_in;
                }
            }
        }
        let turns = |theirs: RawTurn| if me == 0 { [mine, theirs] } else { [theirs, mine] };
        // Some of what an observation shows could not have been predicted, because it was
        // decided out of our sight: an opponent's shot or area flying into view, and the
        // state of a pad we could not see a tick ago. Those are taken from the observation
        // and are not prediction errors; everything else must match exactly.
        let knew_shot = |id: u32| prev.projectiles().iter().any(|p| p.id == id);
        let knew_area = |id: u32| prev.areas().iter().any(|b| b.id == id);
        let enemy_no = (2 - me) as u8;
        let news = view.projectiles.iter().any(|p| p.owner == enemy_no && !knew_shot(p.id))
            || view.areas.iter().any(|b| b.owner == enemy_no && !knew_area(b.id));
        let was_seen = |pos: P| can_see(&self.engine.rules, &self.engine.map, prev.fighters[me].pos, pos);
        let fits = |ours: &View| -> bool {
            if ours == view {
                return true;
            }
            ours.tick == view.tick
                && ours.me == view.me
                && ours.enemy == view.enemy
                && ours.moves == view.moves
                && ours.dashes == view.dashes
                && ours.zone_radius == view.zone_radius
                && ours.next_shrink == view.next_shrink
                // Everything we predicted must be there as predicted; anything extra must be
                // an opponent's shot or area we had no way of knowing about.
                && ours.projectiles.iter().all(|p| view.projectiles.contains(p))
                && view.projectiles.iter().all(|p| ours.projectiles.contains(p) || (p.owner == enemy_no && !knew_shot(p.id)))
                && ours.areas.iter().all(|b| view.areas.contains(b))
                && view.areas.iter().all(|b| ours.areas.contains(b) || (b.owner == enemy_no && !knew_area(b.id)))
                && ours.pickups.len() == view.pickups.len()
                && ours.pickups.iter().zip(&view.pickups).all(|(a, b)| a.id == b.id && (a == b || !was_seen(b.pos)))
                && (news || ours.danger == view.danger)
        };
        let try_all = |from: &State| -> Option<State> {
            for c in &candidates {
                let mut s = *from;
                self.engine.step(&mut s, &turns(*c));
                if s.result.is_some() {
                    continue;
                }
                let ours = View::from_state(&self.engine, &s, me);
                if fits(&ours) {
                    if ours != *view {
                        self.overlay(&mut s, view);
                    }
                    return Some(s);
                }
            }
            None
        };

        if view.enemy.is_some() && self.enemy_visible {
            if let Some(s) = try_all(&prev) {
                self.belief = Some(s);
                return Sync::Exact;
            }
            // The opponent did something our belief said it could not: its hidden cooldowns
            // were wrong. Assume everything it has was ready and try again.
            let mut relaxed = prev;
            let o = &mut relaxed.fighters[1 - me];
            o.cd_move = 0;
            if let Some((a, _)) = attack {
                o.cd_attack[a as usize] = 0;
            }
            if let Some(s) = try_all(&relaxed) {
                self.belief = Some(s);
                return Sync::Relaxed;
            }
            // Or it came to a pad that we can't see, and got nothing: that one had been emptied before.
            if let Some(pr) = self.engine.rules.pickups.as_ref() {
                for (i, pad) in self.engine.map.pads.iter().enumerate() {
                    if !relaxed.pads[i].available || view.pickups.iter().any(|p| p.id as usize == i + 1) {
                        continue;
                    }
                    let left = view.enemy.as_ref().and_then(|x| x.power_ticks_left);
                    let since = match (pad.kind, &pr.power, &pr.health) {
                        // (it has the power-up from there, or from one like it)
                        (victris_engine::map::PadKind::Power, Some(p), _) => p.respawn - left.map_or(p.respawn / 2, |l| p.duration - l),
                        (victris_engine::map::PadKind::Health, _, Some(h)) => h.respawn / 2,
                        _ => continue,
                    };
                    let mut s = relaxed;
                    s.pads[i] = Pad { available: false, respawn_tick: view.tick + since };
                    if let Some(s) = try_all(&s) {
                        self.belief = Some(s);
                        return Sync::Relaxed;
                    }
                }
            }
            // Or a shot hit us that we never saw: it was round a corner a tick ago, and here within one.
            let ended = events.iter().filter(|e| {
                let is = |k: &str, v: &str| e.get(k).and_then(Value::as_str) == Some(v);
                is("kind", "projectile_end") && is("reason", "hit") && e.get("projectile").and_then(Value::as_u64).is_some_and(|id| !knew_shot(id as u32))
            }).count();
            let hits = events.iter().filter(|e| {
                e.get("kind").and_then(Value::as_str) == Some("hit")
                    && e.get("target").and_then(Value::as_i64) == Some(me as i64 + 1)
                    && e.get("attack").and_then(Value::as_str).and_then(|a| self.engine.rules.attack_index(a)).is_some_and(|a| matches!(self.engine.rules.attacks[a as usize].kind, victris_engine::rules::AttackKind::Projectile { .. }))
            });
            let hurt: i32 = hits.filter_map(|e| e.get("damage").and_then(Value::as_i64)).take(ended).sum::<i64>() as i32;
            if hurt > 0 {
                let mut s = relaxed;
                s.fighters[me].hp -= hurt;
                if let Some(s) = try_all(&s) {
                    self.belief = Some(s);
                    return Sync::Relaxed;
                }
            }
            // Nothing fits. Record which parts of the closest prediction were wrong, then
            // take what the observation shows.
            let mut closest: Option<(usize, String, State)> = None;
            for c in &candidates {
                let mut s = relaxed;
                self.engine.step(&mut s, &turns(*c));
                let parts = view_diff(&View::from_state(&self.engine, &s, me), view);
                if closest.as_ref().map(|(n, _, _)| parts.len() < *n).unwrap_or(true) {
                    closest = Some((parts.len(), parts.join("; "), s));
                }
            }
            let (_, why, mut s) = closest.unwrap();
            self.last_mismatch = Some(format!(
                "{why}; before: me at {:?} (state {:?}), opponent at {:?}, sent {:?}",
                prev.fighters[me].pos, prev.fighters[me].state, prev.fighters[1 - me].pos, mine
            ));
            self.overlay(&mut s, view);
            self.belief = Some(s);
            return Sync::Mismatch;
        }

        if view.enemy.is_some() {
            // The opponent came into view. Where it was is a guess, so take what is visible
            // from the observation and assume its step is ready.
            let mut s = prev;
            let mut theirs = RawTurn::IDLE;
            if let (true, Some(x), Some((a, _))) = (self.heard_shot, &view.enemy, attack) {
                // it fired from the tile it is on (or was pushed off since): its shot flies on in the belief, seen or not
                let from = events.iter().filter(|e| e.get("kind").and_then(Value::as_str) == Some("projectile_spawn"));
                let from = from.filter(|e| e.get("owner").and_then(Value::as_i64) == Some(self.enemy_id())).find_map(|e| as_tile(e.get("pos")));
                let o = &mut s.fighters[1 - me];
                o.pos = from.unwrap_or(x.pos);
                (o.alive, o.state) = (true, FState::Idle);
                o.cd_attack[a as usize] = 0;
                o.power_until = x.power_ticks_left.map(|l| view.tick + l - 1).unwrap_or(NO_BUFF);
                theirs = with_attack(RawTurn::IDLE);
            }
            self.engine.step(&mut s, &turns(theirs));
            self.overlay(&mut s, view);
            let o = &mut s.fighters[1 - me];
            o.cd_move = 0;
            if let Some((a, _)) = attack {
                o.cd_attack[a as usize] = (self.engine.rules.attacks[a as usize].cooldown - 1).max(0);
            }
            self.belief = Some(s);
            return Sync::Reacquired;
        }

        // The opponent is out of view. If it was in view a tick ago, one of its moves
        // explains where it went; otherwise leave the ghost where it is.
        let found = if self.enemy_visible { try_all(&prev) } else { None };
        let mut s = match found {
            Some(s) => {
                self.belief = Some(s);
                return Sync::Unseen;
            }
            None => {
                let mut s = prev;
                self.engine.step(&mut s, &turns(RawTurn::IDLE));
                s
            }
        };
        // Hits we landed on a hidden opponent are still reported to us.
        let hits: i32 = events
            .iter()
            .filter(|e| {
                e.get("kind").and_then(Value::as_str) == Some("hit") && e.get("target").and_then(Value::as_i64) == Some(self.enemy_id())
            })
            .filter_map(|e| e.get("damage").and_then(Value::as_i64))
            .sum::<i64>() as i32;
        let exact = s.result.is_none() && fits(&View::from_state(&self.engine, &s, me));
        if exact {
            self.overlay(&mut s, view);
        }
        if !exact {
            self.overlay(&mut s, view);
        }
        if hits > 0 {
            let o = &mut s.fighters[1 - me];
            o.hp = o.hp.min(prev.fighters[1 - me].hp - hits).max(1);
        }
        self.belief = Some(s);
        if exact {
            Sync::Unseen
        } else {
            Sync::UnseenCorrected
        }
    }

    /// `unseen_deeds`: `before` is what was believed a tick ago, whether the opponent was in
    /// sight then, and when and where it last was.
    fn work_out(&mut self, view: &View, events: &[Value], before: (Option<State>, bool, Option<(i32, P)>)) {
        self.maybe_stepped = false;
        let (Some(mut s), me) = (self.belief, self.me) else { return };
        let mut maybe_stepped = false;
        let (e, enemy_no) = (&self.engine, (2 - me) as u8);
        // Out of sight it is moved on by a guess of its turns. A pad that only the guess has taken
        // is still there: what it took shows when it is seen again (below).
        // (`healing`: from the very tick it goes out of sight on, else the pad was gone and what it gave was too)
        if let (Some(was), true) = (before.0, !before.1 || self.healing && view.enemy.is_none()) {
            for (i, d) in e.map.pads.iter().enumerate() {
                if !was.pads[i].available || s.pads[i].available || d.pos == s.fighters[me].pos || view.pickups.iter().any(|p| p.id as usize == i + 1 && p.ready_in > 0) {
                    continue;
                }
                s.pads[i] = was.pads[i];
                if view.enemy.is_none() {
                    let o = &mut s.fighters[1 - me];
                    match d.kind {
                        victris_engine::map::PadKind::Health => o.hp = o.hp.min(was.fighters[1 - me].hp),
                        victris_engine::map::PadKind::Power => o.power_until = was.fighters[1 - me].power_until,
                    }
                }
            }
        }
        // Its hp too: what it had when last seen, less every hit of ours (we are told of each).
        let of = |v: &Value, key: &str| v.get(key).and_then(Value::as_i64) == Some(enemy_no as i64);
        let hurt: i64 = events.iter().filter(|v| of(v, "target") || v.get("kind").and_then(Value::as_str) == Some("collision")).filter_map(|v| v.get("damage").and_then(Value::as_i64)).sum();
        if let (Some(was), true) = (before.0, before.1) {
            self.known_hp = was.fighters[1 - me].hp;
        }
        self.known_hp -= hurt as i32;
        self.told_hurt = hurt as i32;
        // A pad that was there as far as we knew, now seen empty, and we did not take it: it did, and we see how long ago.
        let mut powered = None;
        if let (true, Some(was), None, Some(pr)) = (self.healing, before.0, &view.enemy, e.rules.pickups.as_ref()) {
            for p in view.pickups.iter().filter(|p| p.ready_in > 0 && was.pads[(p.id - 1) as usize].available) {
                let ours = events.iter().any(|v| {
                    v.get("kind").and_then(Value::as_str) == Some("pickup") && v.get("pad").and_then(Value::as_i64) == Some(p.id as i64) && v.get("fighter").and_then(Value::as_i64) != Some(enemy_no as i64)
                });
                if ours {
                    continue;
                }
                match p.kind {
                    victris_engine::map::PadKind::Health => {
                        if let Some(h) = pr.health {
                            self.known_hp = (self.known_hp + h.amount).min(e.rules.max_hp);
                        }
                    }
                    victris_engine::map::PadKind::Power => {
                        if let Some(q) = pr.power {
                            let left = q.duration - (q.respawn - p.ready_in as i32);
                            powered = (left > 0).then_some(view.tick + left - 1);
                        }
                    }
                }
            }
        }
        let known = self.known_hp;
        let o = &mut s.fighters[1 - me];
        if view.enemy.is_none() && before.0.is_some() && known > 0 {
            o.hp = known;
        }
        if let Some(until) = powered {
            o.power_until = until;
        }
        // What we are told it did this tick.
        for v in events.iter().filter(|v| of(v, "fighter") || of(v, "owner")) {
            // The zone hurts by how long it has been outside: the damage shown says which step it is on.
            if let (Some("zone_damage"), Some(d)) = (v.get("kind").and_then(Value::as_str), v.get("damage").and_then(Value::as_i64)) {
                let z = &e.rules.zone;
                if z.damage_step > 0 && s.result.is_none() {
                    let k = ((d as i32 - z.damage_base) / z.damage_step).max(0);
                    // (believed on another step: it has just come onto this one, as far as we know)
                    if (o.ticks_outside - 1).div_euclid(z.damage_step_ticks) != k {
                        o.ticks_outside = k * z.damage_step_ticks + 1;
                    }
                }
            }
            if let (Some("attack" | "repulse" | "area_spawn" | "projectile_spawn"), Some(a)) = (v.get("kind").and_then(Value::as_str), v.get("attack").and_then(Value::as_str).and_then(|a| e.rules.attack_index(a))) {
                o.cd_attack[a as usize] = o.cd_attack[a as usize].max(e.rules.attacks[a as usize].cooldown - 1);
            }
        }
        // A shot flies `speed` tiles in each tick from the one it is fired in: how far it has
        // come says when that was, and the gun has been loading since. (Once it has bounced it is
        // measured from the wall: then it was fired at least that long ago, which says nothing.)
        for p in view.projectiles.iter().filter(|p| p.owner == enemy_no && p.speed > 0) {
            let AttackKind::Projectile { bounces, .. } = e.rules.attacks[p.attack as usize].kind else { continue };
            if p.bounces_left != bounces {
                continue;
            }
            let axis = if (p.target[0] - p.origin[0]).abs() >= (p.target[1] - p.origin[1]).abs() { 0 } else { 1 };
            let flown = (p.exact_pos[axis] - p.origin[axis] * 1000).abs();
            let age = ((flown + p.speed * 1000 - 1) / (p.speed * 1000)).max(1);
            let cd = &mut o.cd_attack[p.attack as usize];
            *cd = (*cd).max(e.rules.attacks[p.attack as usize].cooldown - age);
        }
        // Frost goes off a fixed time after it is thrown.
        for b in view.areas.iter().filter(|b| b.owner == enemy_no) {
            let AttackKind::Area { fuse, .. } = e.rules.attacks[b.attack as usize].kind else { continue };
            let age = (fuse - b.ticks_left + 1).max(1);
            let cd = &mut o.cd_attack[b.attack as usize];
            *cd = (*cd).max(e.rules.attacks[b.attack as usize].cooldown - age);
        }
        if let (Some(x), (Some(was), false, seen)) = (&view.enemy, before) {
            // It was not in sight a tick ago. On a tile we were looking at then, it has come there
            // since: by a dash, whose timer is shown, or by a step.
            let dashed = x.dash_cooldown == e.rules.dash_cooldown - 1;
            if !dashed && x.pos != was.fighters[me].pos && can_see(&e.rules, &e.map, was.fighters[me].pos, x.pos) {
                o.cd_move = (e.rules.move_cooldown - 1 + x.slow_ticks_left.min(1)).max(0);
            }
            maybe_stepped = !dashed && o.cd_move == 0;
            if let Some(pr) = e.rules.pickups.as_ref() {
                let since = seen.map_or(view.tick, |l| view.tick - l.0);
                // the pads it can have taken out of our sight: near enough, and there as far as we knew
                let near = |power: bool, ago: i32, s: &State| {
                    let mut l: Vec<(i32, usize)> = e.map.pads.iter().enumerate()
                        .filter(|(i, p)| matches!(p.kind, victris_engine::map::PadKind::Power) == power && was.pads[*i].available && s.pads[*i].available && !can_see(&e.rules, &e.map, view.me.pos, p.pos))
                        .map(|(i, p)| (chebyshev(p.pos, x.pos), i)).filter(|p| p.0 <= 2 * ago + 3).collect();
                    l.sort_unstable();
                    l.first().map(|p| p.1)
                };
                // The pads we now see empty that were there as far as we knew, and that we did not take: it did, and what it
                // has more is from there. Without this the same pick-up was put on a second pad, which is still full.
                let seen_empty = |power: bool, ready_in: Option<i32>| {
                    if !self.healing {
                        return 0;
                    }
                    view.pickups.iter().filter(move |p| p.ready_in > 0 && matches!(p.kind, victris_engine::map::PadKind::Power) == power && was.pads[(p.id - 1) as usize].available)
                        .filter(move |p| ready_in.is_none_or(|r| (p.ready_in as i32 - r).abs() <= 1))
                        .filter(|p| !events.iter().any(|v| {
                            v.get("kind").and_then(Value::as_str) == Some("pickup") && v.get("pad").and_then(Value::as_i64) == Some(p.id as i64) && v.get("fighter").and_then(Value::as_i64) != Some(enemy_no as i64)
                        }))
                        .count() as i32
                };
                // its power-up runs for a fixed time from the pick-up
                if let (Some(left), Some(p)) = (x.power_ticks_left, pr.power) {
                    let ago = p.duration - left;
                    if (0..=since).contains(&ago) && seen_empty(true, Some(p.respawn - ago)) == 0 {
                        if let Some(i) = near(true, ago, &s) {
                            s.pads[i] = Pad { available: false, respawn_tick: view.tick - ago + p.respawn };
                        }
                    }
                }
                // more hp than it had: a health pad, some time since it was last seen
                if let Some(h) = pr.health {
                    for _ in seen_empty(false, None)..(x.hp - known + h.amount - 1) / h.amount {
                        if let Some(i) = near(false, since, &s) {
                            s.pads[i] = Pad { available: false, respawn_tick: view.tick - since / 2 + h.respawn };
                        }
                    }
                }
            }
        }
        self.belief = Some(s);
        self.maybe_stepped = maybe_stepped;
    }

    /// The belief in the other likely case, when what is shown leaves two: an opponent that came
    /// into view may have stepped there this tick, and cannot step in the next one then.
    pub fn other_case(&self) -> Option<State> {
        let mut s = self.belief.filter(|_| self.maybe_stepped)?;
        s.fighters[1 - self.me].cd_move = self.engine.rules.move_cooldown - 1;
        Some(s)
    }

    /// Sets the belief up from one observation, with no history.
    fn start_from(&mut self, view: &View) {
        let e = &self.engine;
        let me = self.me;
        if view.tick == 0 && self.spawns_known {
            let s = e.new_match(self.seed);
            if View::from_state(e, &s, me) == *view {
                self.belief = Some(s);
                self.from_spawn = true;
                return;
            }
        }
        self.from_spawn = false;
        // A match already under way, or a map we have no spawns for: start from the
        // observation and place the unseen opponent opposite us.
        let mut s = e.new_match(self.seed);
        s.tick = view.tick;
        let first_spawn = e.rules.pickups.as_ref().map(|p| p.first_spawn).unwrap_or(0);
        for pad in s.pads.iter_mut() {
            *pad = Pad { available: view.tick >= first_spawn, respawn_tick: first_spawn };
        }
        let mirror = [e.map.w - 1 - view.me.pos[0], e.map.h - 1 - view.me.pos[1]];
        s.fighters[1 - me].pos = if !e.map.is_wall(mirror) && mirror != view.me.pos {
            mirror
        } else {
            e.map.floor_tiles().find(|p| *p != view.me.pos && !can_see(&e.rules, &e.map, view.me.pos, *p)).unwrap_or(mirror)
        };
        self.overlay(&mut s, view);
        self.belief = Some(s);
    }

    /// Overwrites everything the observation shows. What it does not show is kept.
    fn overlay(&self, s: &mut State, v: &View) {
        let e = &self.engine;
        let me = self.me;
        s.tick = v.tick;
        s.result = None;
        s.zone_radius = v.zone_radius;
        {
            let f = &mut s.fighters[me];
            f.pos = v.me.pos;
            f.hp = v.me.hp;
            f.alive = true;
            f.invulnerable = false;
            f.state = v.me.state;
            if matches!(v.me.state, FState::Recovering | FState::Stunned) {
                f.state_end = v.tick + v.me.state_ticks_left - 1;
            }
            f.cd_move = v.me.cd_move;
            f.cd_dash = v.me.cd_dash;
            f.cd_shout = v.me.cd_shout;
            f.cd_attack = v.me.cd_attack;
            f.power_until = v.me.power_ticks_left.map(|l| v.tick + l - 1).unwrap_or(NO_BUFF);
        }
        {
            let o = &mut s.fighters[1 - me];
            o.alive = true;
            o.invulnerable = false;
            if o.state == FState::Dead {
                o.state = FState::Idle;
            }
            if let Some(x) = &v.enemy {
                o.pos = x.pos;
                o.hp = x.hp;
                o.cd_dash = x.dash_cooldown;
                o.state = x.state;
                if matches!(x.state, FState::Recovering | FState::Stunned) {
                    o.state_end = v.tick + x.state_ticks_left - 1;
                }
                o.power_until = x.power_ticks_left.map(|l| v.tick + l - 1).unwrap_or(NO_BUFF);
                // Time spent outside the zone is not shown, but standing inside resets it:
                // the last tick judged it from this tile against the radius then in force.
                let radius_then = victris_engine::step::zone_radius_at(&e.rules, &e.map, v.tick - 2);
                if chebyshev(x.pos, e.map.center) <= radius_then {
                    o.ticks_outside = 0;
                } else {
                    o.ticks_outside = o.ticks_outside.max(1);
                }
            } else if o.pos == v.me.pos {
                // A ghost cannot share our tile.
                if let Some(p) = e.map.floor_tiles().find(|p| !can_see(&e.rules, &e.map, v.me.pos, *p)) {
                    o.pos = p;
                }
            }
        }

        // Projectiles: everything in view, plus the opponent's shots we believed in that are out of view.
        let mut shots: Vec<Projectile> = Vec::new();
        for p in &v.projectiles {
            let known = s.projectiles().iter().find(|q| q.id == p.id).copied();
            let dx = (p.target[0] - p.origin[0]).abs();
            let dy = (p.target[1] - p.origin[1]).abs();
            let axis = if dx >= dy { 0 } else { 1 };
            let traveled = (p.exact_pos[axis] - p.origin[axis] * 1000).abs();
            let max_travel = match known {
                Some(q) if q.origin == p.origin && q.target == p.target => q.max_travel,
                _ => match e.rules.attacks[p.attack as usize].kind {
                    AttackKind::Projectile { range: Some(r), .. } => r * 1000,
                    _ => UNLIMITED_TRAVEL as i32,
                },
            };
            shots.push(Projectile {
                id: p.id,
                owner: p.owner - 1,
                attack: p.attack,
                origin: p.origin,
                target: p.target,
                traveled,
                max_travel,
                pos: p.pos,
                exact_pos: p.exact_pos,
                speed: p.speed,
                damage: p.damage,
                bounces_left: p.bounces_left,
            });
        }
        for q in s.projectiles() {
            let hidden = q.owner as usize != me && !can_see(&e.rules, &e.map, v.me.pos, q.pos);
            if hidden && !shots.iter().any(|p| p.id == q.id) {
                shots.push(*q);
            }
        }
        shots.sort_by_key(|p| p.id);
        shots.truncate(MAX_PROJECTILES);
        s.projectiles = [EMPTY_PROJECTILE; MAX_PROJECTILES];
        for (i, p) in shots.iter().enumerate() {
            s.projectiles[i] = *p;
        }
        s.n_projectiles = shots.len() as u8;

        let mut areas: Vec<Area> = Vec::new();
        for b in &v.areas {
            let known = s.areas().iter().find(|q| q.id == b.id).copied();
            let explodes_tick = v.tick + b.ticks_left - 1;
            let fuse = match e.rules.attacks[b.attack as usize].kind {
                AttackKind::Area { fuse, .. } => fuse,
                _ => 0,
            };
            areas.push(Area {
                id: b.id,
                owner: b.owner - 1,
                attack: b.attack,
                pos: b.pos,
                origin: known.map(|q| q.origin).unwrap_or(s.fighters[(b.owner - 1) as usize].pos),
                launched_tick: known.map(|q| q.launched_tick).unwrap_or(explodes_tick - fuse),
                explodes_tick,
                radius: b.radius,
                damage: b.damage,
                slow: b.slow,
            });
        }
        for q in s.areas() {
            let hidden = q.owner as usize != me && !can_see(&e.rules, &e.map, v.me.pos, q.pos);
            if hidden && !areas.iter().any(|b| b.id == q.id) {
                areas.push(*q);
            }
        }
        areas.sort_by_key(|b| b.id);
        areas.truncate(MAX_AREAS);
        s.areas = [EMPTY_AREA; MAX_AREAS];
        for (i, b) in areas.iter().enumerate() {
            s.areas[i] = *b;
        }
        s.n_areas = areas.len() as u8;

        for p in &v.pickups {
            let pad = &mut s.pads[(p.id - 1) as usize];
            if p.ready_in == 0 {
                pad.available = true;
                pad.respawn_tick = pad.respawn_tick.min(v.tick);
            } else {
                pad.available = false;
                pad.respawn_tick = v.tick + p.ready_in;
            }
        }
        let top = v.projectiles.iter().map(|p| p.id).chain(v.areas.iter().map(|b| b.id)).max().unwrap_or(0);
        s.next_projectile_id = s.next_projectile_id.max(top + 1);
    }

    /// Keeps the set of tiles the opponent could be on, and moves the belief's ghost into it.
    fn update_possible(&mut self, view: &View, events: &[Value]) {
        let n = self.possible.len();
        let (w, h) = (self.engine.map.w, self.engine.map.h);
        let enemy_no = (2 - self.me) as u8;
        if let Some(x) = &view.enemy {
            self.possible.iter_mut().for_each(|b| *b = false);
            let i = self.idx(x.pos);
            self.possible[i] = true;
            for p in view.projectiles.iter().filter(|p| p.owner == enemy_no) {
                if !self.shots_seen.contains(&p.id) {
                    self.shots_seen.push(p.id);
                }
            }
            return;
        }
        let Some(mut s) = self.belief else { return };
        let me = self.me;
        // A shot of the opponent's new in view (and not bounced yet) says where it was fired
        // from and, by how far it has flown, when.
        let mut fired: Option<(P, i32)> = None;
        // One that has met a wall names the tile it turned at instead: then the tiles from which
        // the same shot can have come, each with the ticks since.
        let mut turned: Vec<(P, i32)> = Vec::new();
        let full = self.engine.rules.attacks.iter().find_map(|a| match a.kind {
            AttackKind::Projectile { bounces, .. } => Some(bounces),
            _ => None,
        }).unwrap_or(0);
        for p in view.projectiles.iter().filter(|p| p.owner == enemy_no) {
            if self.shots_seen.contains(&p.id) {
                continue;
            }
            self.shots_seen.push(p.id);
            if p.speed <= 0 {
                continue;
            }
            let hidden_for = self.enemy_last_seen.map(|(t, _)| view.tick - t).unwrap_or(i32::MAX);
            if p.bounces_left != full {
                if self.shot_origin {
                    // the gun as we know it: a shot since the last one we know of would have needed it loaded
                    let cooldown = self.engine.rules.attacks[p.attack as usize].cooldown;
                    let left = s.fighters[1 - me].cd_attack[p.attack as usize];
                    let mut from = fired_from(&self.engine, view.me.pos, p, TURNED_TICKS);
                    from.retain(|f| left <= 0 || f.1 == cooldown - left || f.1 >= 2 * cooldown - left);
                    // (one that it can have fired while we still saw it says nothing of where it is now)
                    let dash = self.engine.rules.dash_distance.max(1);
                    let seen = self.enemy_last_seen.is_some_and(|(_, at)| from.iter().any(|f| f.1 > hidden_for && chebyshev(f.0, at) < f.1 - hidden_for + dash));
                    if turned.is_empty() && !seen {
                        turned = from;
                    }
                }
                continue;
            }
            let dx = (p.target[0] - p.origin[0]).abs();
            let dy = (p.target[1] - p.origin[1]).abs();
            let axis = if dx >= dy { 0 } else { 1 };
            let traveled = (p.exact_pos[axis] - p.origin[axis] * 1000).abs();
            // ticks played since the start of the tick it was fired on
            let age = ((traveled + p.speed * 1000 - 1) / (p.speed * 1000)).max(1);
            if age <= hidden_for && fired.map(|f| age < f.1).unwrap_or(true) {
                fired = Some((p.origin, age));
            }
        }
        if !self.shot_origin {
            fired = None;
        }
        if !self.possible.iter().any(|b| *b) {
            // No history: anywhere we cannot see.
            for p in self.engine.map.floor_tiles().collect::<Vec<_>>() {
                let i = self.idx(p);
                self.possible[i] = true;
            }
        } else {
            // One tick of movement: a step, or a dash if it may be ready.
            let reach = if s.fighters[1 - me].cd_dash <= 1 { self.engine.rules.dash_distance.max(1) } else { 1 };
            for _ in 0..reach {
                let mut next = self.possible.clone();
                for i in 0..n {
                    if !self.possible[i] {
                        continue;
                    }
                    let p = [(i as i32) % w, (i as i32) / w];
                    for d in 0..8u8 {
                        if !self.engine.map.step_blocked(p, d) {
                            let q = add(p, DIR_VEC[d as usize]);
                            next[(q[1] * w + q[0]) as usize] = true;
                        }
                    }
                }
                self.possible = next;
            }
        }
        if let Some((origin, age)) = fired {
            // the tiles it can have stepped to since it fired: one step a tick after the firing tick
            let mut from = vec![false; n];
            let oi = self.idx(origin);
            from[oi] = true;
            for _ in 1..age {
                let mut next = from.clone();
                for i in 0..n {
                    if !from[i] {
                        continue;
                    }
                    let p = [(i as i32) % w, (i as i32) / w];
                    for d in 0..8u8 {
                        if !self.engine.map.step_blocked(p, d) {
                            let q = add(p, DIR_VEC[d as usize]);
                            next[(q[1] * w + q[0]) as usize] = true;
                        }
                    }
                }
                from = next;
            }
            let keep: Vec<bool> = (0..n).map(|i| from[i] && {
                let p = [(i as i32) % w, (i as i32) / w];
                p != view.me.pos && !can_see(&self.engine.rules, &self.engine.map, view.me.pos, p)
            }).collect();
            if keep.iter().any(|b| *b) {
                self.possible = keep;
                // the ghost goes to the firing tile, or the nearest tile to it still possible
                let mut best: Option<(i32, P)> = None;
                for i in 0..n {
                    if self.possible[i] {
                        let p = [(i as i32) % w, (i as i32) / w];
                        let d = chebyshev(p, origin);
                        if best.map(|(bd, _)| d < bd).unwrap_or(true) {
                            best = Some((d, p));
                        }
                    }
                }
                if let Some((_, p)) = best {
                    s.fighters[1 - me].pos = p;
                    // its gun was emptied on the firing tick
                    if let Some((gi, cd)) = self.engine.rules.attacks.iter().enumerate().find_map(|(i, a)| match a.kind {
                        AttackKind::Projectile { .. } => Some((i, a.cooldown)),
                        _ => None,
                    }) {
                        s.fighters[1 - me].cd_attack[gi] = (cd - age).max(0) as _;
                    }
                    self.belief = Some(s);
                }
            }
        }
        if fired.is_none() && !turned.is_empty() {
            // on a tile it can have reached since from one of them, by a step a tick or a dash
            let dashed = if s.fighters[1 - me].cd_dash <= 1 { self.engine.rules.dash_distance.max(1) - 1 } else { 0 };
            let keep: Vec<bool> = (0..n).map(|i| self.possible[i] && {
                let p = [(i as i32) % w, (i as i32) / w];
                turned.iter().any(|(q, age)| chebyshev(p, *q) <= if *age > 1 { age - 1 + dashed } else { 0 }) && p != view.me.pos && !can_see(&self.engine.rules, &self.engine.map, view.me.pos, p)
            }).collect();
            if keep.iter().any(|b| *b) {
                self.possible = keep;
            }
        }
        // A hit of ours that ended on a hidden opponent says where it stood.
        let hit_at = events.iter().find_map(|e| {
            if e.get("kind").and_then(Value::as_str) == Some("projectile_end") && e.get("reason").and_then(Value::as_str) == Some("hit") {
                as_tile(e.get("pos")).filter(|p| *p != view.me.pos && p[0] >= 0 && p[1] >= 0 && p[0] < w && p[1] < h)
            } else {
                None
            }
        });
        // It is not on any tile we can see, nor on ours.
        for i in 0..n {
            if self.possible[i] {
                let p = [(i as i32) % w, (i as i32) / w];
                if p == view.me.pos || can_see(&self.engine.rules, &self.engine.map, view.me.pos, p) {
                    self.possible[i] = false;
                }
            }
        }
        if let Some(p) = hit_at {
            if !can_see(&self.engine.rules, &self.engine.map, view.me.pos, p) {
                self.possible.iter_mut().for_each(|b| *b = false);
                let i = self.idx(p);
                self.possible[i] = true;
            }
        }
        if !self.possible.iter().any(|b| *b) {
            for p in self.engine.map.floor_tiles().collect::<Vec<_>>() {
                if p != view.me.pos && !can_see(&self.engine.rules, &self.engine.map, view.me.pos, p) {
                    let i = self.idx(p);
                    self.possible[i] = true;
                }
            }
        }
        // Keep the ghost on a possible tile: the nearest one to where we believed it was.
        let ghost = s.fighters[1 - me].pos;
        if !self.possible.get(self.idx(ghost)).copied().unwrap_or(false) {
            let mut best: Option<(i32, P)> = None;
            for i in 0..n {
                if self.possible[i] {
                    let p = [(i as i32) % w, (i as i32) / w];
                    let d = chebyshev(p, ghost);
                    if best.map(|(bd, _)| d < bd).unwrap_or(true) {
                        best = Some((d, p));
                    }
                }
            }
            if let Some((_, p)) = best {
                s.fighters[1 - me].pos = p;
                self.belief = Some(s);
            }
        }
    }
}
