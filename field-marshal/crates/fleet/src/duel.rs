//! The one play test and the one speed test: a bot exactly as it would go to the ladder, its program with its
//! own bot file, against another one.
//!
//!   fleet duel NEW OLD [--games 200] [--at-once 1] [--seed 1]    whole games, NEW's score, and the lines a move of both
//!   fleet speed BOT [BOT ..]                                     the lines a move of each on the same positions, alone
//!
//! NEW, OLD and BOT are release folders: `marshal` and `playbooks/default.json`. Each bot is a process of its own that
//! gets the ladder's frames (`hello`, an observation a tick, `end`) and the ladder's time limits, so what counts here is
//! what counts there: a part that is not switched on, a file that is not found and a turn that comes too late all show.
//! Nothing here touches the ladder.
//!
//! Games come in pairs, the same map and seed twice with the seats changed. Both bots think at the same time on this
//! machine, as two of ours do on the ladder's day; for the speed of one alone there is `speed`. One JSON line for every
//! finished game, from NEW's side (`fleet release gate` reads them), and the sum in words at the end.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use victris_engine::dice::Rng;
use victris_engine::events::{visible_events, Event};
use victris_engine::geom::{add, DIR_VEC, P};
use victris_engine::observe::View;
use victris_engine::pvnet::turns;
use victris_engine::turn::DirIn;
use victris_engine::{shipped, Engine, RawTurn, State};

/// How a bot is started.
#[derive(Clone, Debug)]
pub struct Side {
    pub program: PathBuf,
    pub args: Vec<String>,
    /// where it writes its log, from which the lines a move are read
    pub logs: Option<PathBuf>,
}

impl Side {
    /// A release folder's bot, with its log in `logs`.
    pub fn release(folder: &Path, name: &str, logs: &Path) -> Result<Side, String> {
        let (program, book) = (folder.join("marshal"), folder.join("playbooks").join("default.json"));
        for f in [&program, &book] {
            if !f.is_file() {
                return Err(format!("no {}", f.display()));
            }
        }
        let logs = logs.join(name);
        let mut args: Vec<String> = ["--bot", name, "--stdio", "--playbooks"].map(String::from).to_vec();
        args.extend([book.display().to_string(), "--log-dir".into(), logs.display().to_string()]);
        // A bot that thinks on another machine plays here with its own brain.
        if std::fs::read_to_string(&book).is_ok_and(|t| t.contains("\"link\"")) {
            args.push("--local".into());
        }
        Ok(Side { program, args, logs: Some(logs) })
    }
}

/// A bot's process.
struct Bot {
    child: Child,
    /// None: it is told that nothing more comes
    to: Option<ChildStdin>,
    from: Receiver<(Instant, String)>,
    /// whether it has answered a `hello` yet
    up: bool,
}

/// What a program gets for its first answer: on the ladder a bot is there only once it has started, which no match waits for.
const STARTS: Duration = Duration::from_secs(60);

/// How long a program may take to write the end of its log.
const ENDS: Duration = Duration::from_secs(2);

impl Drop for Bot {
    fn drop(&mut self) {
        self.to = None;
        let until = Instant::now() + ENDS;
        while matches!(self.child.try_wait(), Ok(None)) && Instant::now() < until { std::thread::sleep(Duration::from_millis(5)); }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Bot {
    fn start(side: &Side) -> Result<Bot, String> {
        let mut child = Command::new(&side.program).args(&side.args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| format!("cannot start {}: {e}", side.program.display()))?;
        let (to, out) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let (tx, from) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines() {
                let Ok(line) = line else { break };
                if tx.send((Instant::now(), line)).is_err() {
                    break;
                }
            }
        });
        Ok(Bot { child, to: Some(to), from, up: false })
    }

    fn send(&mut self, frame: &Value) {
        let Some(to) = &mut self.to else { return };
        let _ = writeln!(to, "{frame}");
        let _ = to.flush();
    }

    /// Waits until it is ready for the match that `hello` told it of at `sent`.
    fn ready(&mut self, sent: Instant, startup_ms: i32) -> bool {
        let may = Duration::from_millis(startup_ms as u64);
        self.up = self.reply(sent + if self.up { may } else { may.max(STARTS) }, |v| v["type"] == "ready").is_some();
        self.up
    }

    /// The next frame that `is` takes and when it came, or None if there is none before `until`. Others are passed over,
    /// as the ladder passes over a turn that comes too late.
    fn reply(&self, until: Instant, is: impl Fn(&Value) -> bool) -> Option<(Instant, Value)> {
        loop {
            match self.from.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok((at, line)) => {
                    if let Some(v) = serde_json::from_str::<Value>(&line).ok().filter(&is) {
                        return Some((at, v)).filter(|_| at <= until);
                    }
                }
                Err(RecvTimeoutError::Timeout) => return None,
                Err(RecvTimeoutError::Disconnected) => return None,
            }
        }
    }
}

/// The ladder's first frame of a match for fighter `me`.
fn hello(map: usize, seed: i64, me: usize, id: &str) -> Value {
    let rules: Value = serde_json::from_str(shipped::RULES_JSON).unwrap();
    let m: Value = serde_json::from_str(shipped::MAPS_JSON[map]).unwrap();
    let pads: Vec<Value> = m["pickups"].as_array().into_iter().flatten().enumerate().map(|(i, p)| json!({ "id": i + 1, "pos": p["pos"], "kind": p["kind"] })).collect();
    let l = &rules["limits"];
    json!({
        "type": "hello", "protocol_version": "0.7", "match_id": id, "bot_id": me + 1, "opponent": { "bot_id": 2 - me, "name": "duel" },
        "map": m["tiles"], "map_name": m["name"], "pickups": pads, "seed_public": seed,
        "deadlines": { "startup_ms": l["startup_ms"], "tick_ms": l["tick_ms"], "match_budget_ms": l["match_budget_ms"] },
        "rules": rules,
    })
}

/// How one bot did in one game.
#[derive(Clone, Copy, Debug, Default)]
pub struct Did {
    /// turns that did not come in time
    pub late: u32,
    /// parts of turns the game refused (`refused`)
    pub refused: u32,
    pub mean_ms: f64,
    pub max_ms: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Game {
    pub map: &'static str,
    pub seed: i64,
    /// NEW's seat, 0 or 1
    pub seat: usize,
    /// 1 won, 0.5 drawn, 0 lost, for NEW
    pub score: f64,
    pub reason: &'static str,
    pub ticks: i32,
    /// NEW and OLD
    pub did: [Did; 2],
}

/// Parts of a turn that the game refused and that the bot could have known of. The other fighter can step into our way, and then our attack is judged from the
/// tile we did not leave: an aim that was right from the next one can be wrong from there.
fn refused(seen: &[&Event], turn: &RawTurn, stood: P, stands: P) -> u32 {
    let stopped = matches!(turn.mv, DirIn::Dir(_)) && stands == stood;
    seen.iter().filter(|x| matches!(x, Event::Rejected { part, .. } if !(stopped && *part == "attack"))).count() as u32
}

/// Plays one game between two running bots; `bots[0]` is NEW and sits on `seat`.
fn play(map: usize, seed: i64, seat: usize, bots: &mut [Bot; 2], id: &str) -> Result<Game, String> {
    let e = Engine::shipped(shipped::MAP_NAMES[map]);
    let limits = e.rules.limits.clone();
    let ms = |n: i32| Duration::from_millis(n as u64);
    // who sits where: fighter f is bot `who[f]`
    let who = [seat, 1 - seat];
    let began = Instant::now();
    for f in 0..2 {
        bots[who[f]].send(&hello(map, seed, f, id));
    }
    for (b, name) in bots.iter_mut().zip(["NEW", "OLD"]) {
        // A bot that cannot even start would lose every game to a file that is not there: that is no result.
        if !b.ready(began, limits.startup_ms) { return Err(format!("{name} did not answer `hello`")); }
    }
    let mut s = e.new_match(seed);
    let mut told: [Vec<Value>; 2] = Default::default();
    let mut left = [ms(limits.match_budget_ms); 2];
    let (mut did, mut spent, mut in_a_row) = ([Did::default(); 2], [Duration::ZERO; 2], [0; 2]);
    let mut out = None;
    while s.result.is_none() && out.is_none() {
        let tick = s.tick;
        let mut sent = [began; 2];
        for f in 0..2 {
            let mut o = View::from_state(&e, &s, f).to_json(&e);
            o["events"] = json!(std::mem::take(&mut told[f]));
            o["self"]["budget_ms_left"] = json!(left[f].as_millis() as u64);
            sent[f] = Instant::now();
            bots[who[f]].send(&o);
        }
        let mut turns = [RawTurn::IDLE; 2];
        for f in 0..2 {
            let may = ms(limits.tick_ms).min(left[f]);
            let reply = bots[who[f]].reply(sent[f] + may, |v| v["tick"] == tick);
            let took = reply.as_ref().map_or(may, |(at, _)| at.saturating_duration_since(sent[f]));
            left[f] = left[f].saturating_sub(took);
            let d = &mut did[who[f]];
            spent[who[f]] += took;
            d.max_ms = d.max_ms.max(took.as_secs_f64() * 1e3);
            match reply {
                Some((_, v)) => {
                    turns[f] = RawTurn::from_json(Some(&v), &e.rules);
                    in_a_row[f] = 0;
                }
                None => {
                    d.late += 1;
                    in_a_row[f] += 1;
                    told[f].push(json!({ "kind": "rejected", "fighter": f + 1, "part": "(message)", "reason": "timeout" }));
                    if in_a_row[f] >= limits.max_consecutive_failures {
                        out = Some(f);
                    }
                }
            }
        }
        let mut events = Vec::new();
        let stood = [s.fighters[0].pos, s.fighters[1].pos];
        e.step_events(&mut s, &turns, &mut events);
        for f in 0..2 {
            let seen = visible_events(&e, &s, f, &events);
            did[who[f]].refused += refused(&seen, &turns[f], stood[f], s.fighters[f].pos);
            told[f].extend(seen.iter().map(|x| x.to_json(&e)));
        }
    }
    let (winner, reason) = match (out, &s.result) {
        (Some(f), _) => (Some(1 - f), "disqualified"),
        (None, Some(r)) => (r.winner.map(|w| w as usize - 1), r.reason.name()),
        (None, None) => unreachable!(),
    };
    for f in 0..2 {
        let result = winner.map_or("draw", |w| if w == f { "win" } else { "loss" });
        bots[who[f]].send(&json!({ "type": "end", "match_id": id, "result": result, "reason": reason, "final_tick": s.tick, "opponent_version": null, "replay_url": null, "rating_change": null }));
    }
    for (d, t) in did.iter_mut().zip(spent) {
        d.mean_ms = t.as_secs_f64() * 1e3 / s.tick.max(1) as f64;
    }
    Ok(Game { map: shipped::MAP_NAMES[map], seed, seat, score: winner.map_or(0.5, |w| (who[w] == 0) as u32 as f64), reason, ticks: s.tick, did })
}

/// Plays `games` games, `at_once` at a time, and hands each to `done` as it ends.
pub fn duel(sides: &[Side; 2], games: u32, at_once: u32, seed: i64, ready: impl Fn() + Sync, done: impl Fn(&Game) + Sync) -> Result<Vec<Game>, String> {
    let (next, all, wrong) = (AtomicU32::new(0), Mutex::new(Vec::new()), Mutex::new(None));
    std::thread::scope(|scope| {
        for _ in 0..at_once.max(1) {
            scope.spawn(|| {
                let mut bots: Option<[Bot; 2]> = None;
                loop {
                    let k = next.fetch_add(1, Ordering::Relaxed);
                    if k >= games || wrong.lock().unwrap().is_some() {
                        return;
                    }
                    ready();
                    let pair = (k / 2) as usize;
                    // A bot that died plays the next game with a new process.
                    if bots.as_mut().is_some_and(|b| b.iter_mut().any(|b| !matches!(b.child.try_wait(), Ok(None)))) {
                        bots = None;
                    }
                    let game = (|| {
                        let two = match &mut bots {
                            Some(b) => b,
                            None => bots.insert([Bot::start(&sides[0])?, Bot::start(&sides[1])?]),
                        };
                        play(pair % 3, seed * 100_000 + pair as i64, k as usize % 2, two, &format!("duel-{seed}-{k}"))
                    })();
                    match game {
                        Ok(g) => {
                            done(&g);
                            all.lock().unwrap().push(g);
                        }
                        Err(e) => {
                            wrong.lock().unwrap().get_or_insert(e);
                            return;
                        }
                    }
                }
            });
        }
    });
    match wrong.into_inner().unwrap() {
        Some(e) => Err(e),
        None => Ok(all.into_inner().unwrap()),
    }
}

/// The score of the games and how far off it can be (95 in 100). The games of a pair are not independent of each other, so the
/// pairs are what is counted; a game without its other half stands for a pair of its own.
pub fn score(games: &[Game]) -> (f64, f64) {
    let mut pairs = std::collections::BTreeMap::<i64, Vec<f64>>::new();
    for g in games {
        pairs.entry(g.seed).or_default().push(g.score);
    }
    let means: Vec<f64> = pairs.values().map(|v| v.iter().sum::<f64>() / v.len() as f64).collect();
    let n = means.len() as f64;
    let mean = games.iter().map(|g| g.score).sum::<f64>() / games.len().max(1) as f64;
    if n < 2.0 {
        return (mean, f64::NAN);
    }
    let middle = means.iter().sum::<f64>() / n;
    let var = means.iter().map(|x| (x - middle).powi(2)).sum::<f64>() / (n - 1.0);
    (mean, 1.96 * (var / n).sqrt())
}

/// The same in words.
pub fn points(games: &[Game]) -> String {
    match (games.len(), score(games)) {
        (0, _) => "no games".into(),
        (n, (mean, off)) if off.is_nan() => format!("{:.1}% of {n} games, too few to say how far off that is", 100.0 * mean),
        (n, (mean, off)) => format!("{:.1}% +-{:.1} of {n} games", 100.0 * mean, 100.0 * off),
    }
}

/// New lines a move of every match in a bot's log, by map.
pub fn lines(side: &Side) -> Vec<(String, f64)> {
    let files = side.logs.iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten();
    let text: Vec<String> = files.filter_map(|f| std::fs::read_to_string(f.path()).ok()).collect();
    text.iter().flat_map(|t| t.lines()).filter(|l| l.contains("\"t\":\"match\"")).filter_map(|l| {
        let v: Value = serde_json::from_str(l).ok()?;
        Some((v["map"].as_str()?.to_string(), v["fresh_avg"].as_f64()?))
    }).collect()
}

/// The ticks of a match that `speed` goes through on each map, and what the ladder takes between a turn and the next observation.
const TICKS: i32 = 60;
const WAY: Duration = Duration::from_millis(100);

/// What a fighter does in such a match: half of the time a step towards the other, else any turn there is.
pub fn some_turn(e: &Engine, s: &State, x: usize, rng: &mut Rng) -> RawTurn {
    let (at, to) = (s.fighters[x].pos, s.fighters[1 - x].pos);
    let near = |d: u8| { let p = add(at, DIR_VEC[d as usize]); (p[0] - to[0]).pow(2) + (p[1] - to[1]).pow(2) };
    let step = (0..8u8).filter(|d| !e.map.step_blocked(at, *d)).min_by_key(|d| near(*d));
    match step {
        Some(d) if rng.unit() < 0.5 => RawTurn::step(d),
        _ => {
            let mut all = Vec::new();
            turns(e, s, x, &mut all);
            all[rng.below(all.len())]
        }
    }
}

/// Lets one bot think through the same three matches as every other, alone, at the ladder's pace, and gives the new lines a
/// move on each map. The turns of those matches are not the bot's own: it is told what was played (`played`), so every bot
/// meets the same positions.
pub fn speed(side: &Side) -> Result<Vec<(String, f64)>, String> {
    let mut bot = Bot::start(side)?;
    for map in 0..3 {
        let e = Engine::shipped(shipped::MAP_NAMES[map]);
        let limits = e.rules.limits.clone();
        let mut s: State = e.new_match(1);
        let mut rng = Rng::new(map as u64 + 1);
        bot.send(&hello(map, 1, 0, &format!("speed-{map}")));
        if !bot.ready(Instant::now(), limits.startup_ms) { return Err("the bot did not answer `hello`".into()); }
        let mut told = Vec::new();
        while s.result.is_none() && s.tick < TICKS {
            let mut o = View::from_state(&e, &s, 0).to_json(&e);
            o["events"] = json!(std::mem::take(&mut told));
            o["self"]["budget_ms_left"] = json!(limits.match_budget_ms);
            bot.send(&o);
            let tick = s.tick;
            bot.reply(Instant::now() + Duration::from_secs(10), |v| v["tick"] == tick).ok_or_else(|| format!("no turn for tick {tick} on {}", e.map.name))?;
            let turns = [0, 1].map(|f| some_turn(&e, &s, f, &mut rng));
            bot.send(&json!({ "type": "played", "tick": tick, "turn": turn(&e, &turns[0]) }));
            std::thread::sleep(WAY);
            let mut events = Vec::new();
            e.step_events(&mut s, &turns, &mut events);
            told = visible_events(&e, &s, 0, &events).iter().map(|x| x.to_json(&e)).collect();
        }
        bot.send(&json!({ "type": "end", "match_id": format!("speed-{map}"), "result": "draw", "reason": "speed", "final_tick": s.tick }));
    }
    // its log is written when it has read the last `end`: the queue frame it answers with says so
    bot.reply(Instant::now() + Duration::from_secs(5), |v| v["type"] == "queue");
    Ok(lines(side))
}

/// A turn as a bot writes it.
fn turn(e: &Engine, t: &RawTurn) -> Value {
    use victris_engine::geom::DIR_NAMES;
    use victris_engine::turn::{AttackIn, DirIn, TargetIn};
    let mut o = json!({});
    for (name, d) in [("move", t.mv), ("dash", t.dash)] {
        if let DirIn::Dir(d) = d {
            o[name] = json!(DIR_NAMES[d as usize]);
        }
    }
    if let AttackIn::Named { attack, target } = t.attack {
        o["attack"] = json!({ "name": e.rules.attacks[attack as usize].name });
        if let TargetIn::Tile(p) = target {
            o["attack"]["target"] = json!(p);
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both step onto the same tile, so nobody moves, and an attack on the tile we meant to leave is one on our own.
    #[test]
    fn an_attack_whose_step_was_stopped_is_no_fault() {
        let e = Engine::shipped("arena-21");
        let mut s = e.new_match(1);
        let free = |p: P| !e.map.is_wall(p);
        let at = (3..18).flat_map(|y| (3..18).map(move |x| [x, y])).find(|p| (0..3).all(|k| free([p[0] + k, p[1]]))).unwrap();
        (s.fighters[0].pos, s.fighters[1].pos) = (at, [at[0] + 2, at[1]]);
        let count = |ours: RawTurn, theirs: RawTurn| {
            let (mut next, mut events) = (s, Vec::new());
            e.step_events(&mut next, &[ours, theirs], &mut events);
            refused(&visible_events(&e, &next, 0, &events), &ours, at, next.fighters[0].pos)
        };
        let (east, west) = (RawTurn::step(2), RawTurn::step(6));
        assert_eq!(count(east.with_attack(0, at), RawTurn::IDLE), 0, "the step leads away, and the shot goes back");
        assert_eq!(count(east.with_attack(0, at), west), 0, "the step was stopped");
        assert_eq!(count(RawTurn::IDLE.with_attack(0, at), west), 1, "a shot at our own tile");
    }
}
