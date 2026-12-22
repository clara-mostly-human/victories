//! Moves from a log (`data/chip/`) run through the router again, with any rules, and the
//! summary of a log: who got how much of the chip and how many lines, by what the bots saw.

use super::{Doing, Moved, Need, Points, Router, Rules, Say};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

/// Reads a log line. Points and parts in it are what the router gave at the time.
pub fn from_json(v: &Value) -> Option<Moved> {
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("?").to_string();
    let num = |k: &str| v.get(k).and_then(Value::as_f64);
    let part = |k: &str| v.get("parts").and_then(|p| p.get(k)).and_then(Value::as_f64).unwrap_or(0.0);
    let other = |o: &Value| {
        let doing = [Doing::Rest, Doing::Ponder, Doing::Think].into_iter().find(|d| Some(d.name()) == o.get(1).and_then(Value::as_str))?;
        Some((o.get(0)?.as_str()?.to_string(), doing, o.get(2)?.as_f64()?, o.get(3)?.as_f64()?))
    };
    let others = v.get("others").and_then(Value::as_array).map(|a| a.iter().filter_map(other).collect()).unwrap_or_default();
    let think_us = (num("think_ms")? * 1000.0) as u64;
    let ponder_us = (num("ponder_ms").unwrap_or(0.0) * 1000.0) as u64;
    Some(Moved {
        bot: text("bot"),
        match_id: text("match"),
        map: text("map"),
        opponent: text("opponent"),
        rating: num("rating"),
        need: Need::from_json(v),
        points: Points { sight: part("sight"), hp: part("hp"), unclear: part("unclear"), dying: part("dying"), strong: part("strong"), clock: part("clock") },
        most: num("most").unwrap_or(1.0) as usize,
        kept: num("kept"),
        at_us: (num("ts")? * 1000.0) as u64,
        think_us,
        ponder_us,
        first: num("first").unwrap_or(0.0),
        part_us: num("part").unwrap_or(0.0) * think_us as f64,
        ponder_part_us: num("ponder_part").unwrap_or(0.0) * ponder_us as f64,
        core_us: (num("cores").unwrap_or(1.0) * think_us as f64) as u64,
        new: num("reckoned").unwrap_or(0.0),
        lines: num("lines").map(|l| l as u64),
        changes: num("changes").unwrap_or(0.0) as u32,
        others,
    })
}

/// The moves in a log file, plain or packed.
pub fn read(path: &Path) -> Result<Vec<Moved>, String> {
    let f = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let r: Box<dyn Read> = if path.extension().is_some_and(|x| x == "gz") { Box::new(flate2::read::GzDecoder::new(f)) } else { Box::new(f) };
    Ok(BufReader::new(r).lines().map_while(|l| l.ok()).filter_map(|l| serde_json::from_str::<Value>(&l).ok()).filter_map(|v| from_json(&v)).collect())
}

/// The log files whose hour began at `since_ms` or later (or the hour before it).
pub fn files(root: &Path, since_ms: i64) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = std::fs::read_dir(super::serve::log_dir(root))
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.to_string_lossy().contains(".jsonl"))
        .filter(|p| p.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).is_some_and(|d| d.as_millis() as i64 >= since_ms))
        .collect();
    all.sort();
    all
}

/// Lines a search can keep at most (`tree_pv_flow_nodes`: its store has room for so many positions, and keeps a part of them). A
/// fight that stands still would pile them up without an end here.
const MOST_KEPT: f64 = 1e6;

/// The same moves at the same times, shared out afresh by `rules`, with lines as the router reckons them (`Rules::lines_ms`): of all
/// the lines a search has at the end of its wait, the same part stays for the next move as stayed then. Bots named in `silent` do not
/// report: the router only knows when they are in a match, as with a bot on an older release.
/// Their moves are not in the answer.
pub fn run(moves: &[Moved], rules: Rules, silent: &[String]) -> Vec<Moved> {
    let is_silent = |b: &str| silent.iter().any(|s| s == b);
    // time, then order: what ends before what begins
    let mut events: Vec<(u64, u8, usize)> = Vec::new();
    let mut games: BTreeMap<(&str, &str), (u64, u64)> = BTreeMap::new();
    let mut last_of: HashMap<&str, usize> = HashMap::new();
    let mut order: Vec<usize> = (0..moves.len()).collect();
    order.sort_by_key(|i| moves[*i].at_us);
    let mut next: Vec<Option<u64>> = vec![None; moves.len()];
    for &i in &order {
        if let Some(p) = last_of.insert(&moves[i].bot, i) {
            next[p] = Some(moves[i].at_us);
        }
    }
    for &i in &order {
        let m = &moves[i];
        let end = m.at_us + m.think_us + m.ponder_us;
        if is_silent(&m.bot) {
            let g = games.entry((&m.bot, &m.match_id)).or_insert((m.at_us, end));
            g.1 = g.1.max(end);
            continue;
        }
        events.push((m.at_us, 2, i));
        let thought = m.at_us + m.think_us;
        if next[i].is_none_or(|n| n > thought) {
            events.push((thought, 1, i));
        }
        if next[i].is_none_or(|n| n > end) {
            events.push((end, 0, i));
        }
    }
    let mut quiet: Vec<(u64, i64)> = games.values().flat_map(|g| [(g.0, 1i64), (g.1, -1)]).collect();
    quiet.sort();
    events.sort();
    let mut router = Router::new(rules);
    let mut ids: BTreeMap<&str, (u64, String)> = BTreeMap::new();
    let (mut q, mut on) = (0usize, 0i64);
    let mut n = 0u64;
    for (at, kind, i) in events {
        while q < quiet.len() && quiet[q].0 <= at {
            on += quiet[q].1;
            router.set_silent(on.max(0) as usize, quiet[q].0);
            q += 1;
        }
        router.expire(at);
        let m = &moves[i];
        let fresh = ids.len() as u64 + 1;
        let (id, game) = ids.entry(&m.bot).or_insert_with(|| (fresh, String::new()));
        if game.is_empty() {
            router.hear(*id, Say::Hi { bot: m.bot.clone() }, at);
        }
        if *game != m.match_id {
            *game = m.match_id.clone();
            if let Some(r) = m.rating {
                router.ratings.insert(m.opponent.clone(), r);
            }
            router.hear(*id, Say::Match { id: m.match_id.clone(), map: m.map.clone(), opponent: m.opponent.clone() }, at);
        }
        n += 1;
        let say = match kind {
            2 => {
                // (up to this moment, so that the lines of the wait are in)
                router.count(at);
                let had = router.bots.get(id).map_or(0.0, |b| b.lines);
                Say::Think { n, most: m.most, can: None, need: Need { have: m.kept.map_or(0.0, |k| (k * had).min(MOST_KEPT)) as u64, ..m.need.clone() } }
            }
            1 if m.ponder_us > 0 => Say::Ponder { n, most: m.most, ms: m.ponder_us as f64 / 1000.0, lines: None },
            _ => Say::Rest { n, lines: None },
        };
        router.hear(*id, say, at);
    }
    let last = ids.values().map(|x| x.0).collect::<Vec<_>>();
    for id in last {
        router.hear(id, Say::Over, u64::MAX / 4);
    }
    router.done
}

/// How the moves given went on average.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mean {
    pub moves: usize,
    /// of the chip, by time
    pub part: f64,
    /// lines when the turn was due, and the new ones of them
    pub lines: f64,
    pub new: f64,
}

pub fn mean<'a>(moves: impl Iterator<Item = &'a Moved>) -> Mean {
    let (mut m, mut us) = (Mean::default(), 0.0);
    for x in moves {
        m.moves += 1;
        us += x.think_us as f64;
        m.part += x.part_us;
        m.lines += x.total();
        m.new += x.total() - x.need.have as f64;
    }
    let n = m.moves.max(1) as f64;
    Mean { moves: m.moves, part: m.part / us.max(1.0), lines: m.lines / n, new: m.new / n }
}

/// What `super::plan` makes large, for a whole log: the mean over the moves of log2 of their lines, by what hangs on each. One more is
/// twice the lines for everybody.
pub fn worth(moves: &[Moved], rules: &Rules) -> f64 {
    let (mut sum, mut all) = (0.0, 0.0);
    for m in moves.iter().filter(|m| m.total() > 0.0) {
        let w = m.points.weight().powf(rules.tilt);
        sum += w * m.total().max(1000.0).log2();
        all += w;
    }
    sum / f64::max(all, 1e-9)
}

pub const SIGHT: [&str; 5] = ["in sight, near", "in sight, middle", "in sight, far", "just out of sight", "out of sight"];
pub const LEAD: [&str; 3] = ["even or behind", "a little ahead", "far ahead"];

/// The row and the column of a move in the summary's table.
pub fn place(m: &Moved, r: &Rules) -> (usize, usize) {
    let row = match (m.need.seen, m.need.away) {
        (true, Some(d)) if d <= r.near => 0,
        (true, Some(d)) if d <= r.mid => 1,
        (true, _) => 2,
        _ if m.need.lost.is_some_and(|t| t <= r.lost_ticks) => 3,
        _ => 4,
    };
    let col = match m.need.hp {
        Some([a, b]) if a - b >= r.lead as i64 => 2,
        Some([a, b]) if a > b => 1,
        _ => 0,
    };
    (row, col)
}

/// The summary: thousand lines at the turn and part of the chip by what the bot saw, then by bot.
pub fn summary(moves: &[Moved], rules: &Rules) -> String {
    let mut out = String::new();
    let all = mean(moves.iter());
    out.push_str(&format!("{} moves, {:.0},000 lines when the turn was due, {:.0},000 of them new; {:.1}% of the chip on average; by what hangs on each move, log2 of the lines {:.3}\n\n", all.moves, all.lines / 1e3, all.new / 1e3, all.part * 100.0, worth(moves, rules)));
    out.push_str(&format!("{:<20}{:>26}{:>26}{:>26}\n", "thousand lines, part", LEAD[0], LEAD[1], LEAD[2]));
    for (row, name) in SIGHT.iter().enumerate() {
        out.push_str(&format!("{name:<20}"));
        for col in 0..3 {
            let m = mean(moves.iter().filter(|m| place(m, rules) == (row, col)));
            out.push_str(&if m.moves == 0 { format!("{:>26}", "-") } else { format!("{:>26}", format!("{:.0} {:.0}% ({})", m.lines / 1e3, m.part * 100.0, m.moves)) });
        }
        out.push('\n');
    }
    out.push('\n');
    let mut bots: Vec<&str> = moves.iter().map(|m| m.bot.as_str()).collect();
    bots.sort();
    bots.dedup();
    for b in bots {
        let m = mean(moves.iter().filter(|m| m.bot == b));
        out.push_str(&format!("{b:<20}{:>7.0},000 lines, {:>3.0}% of the chip ({} moves)\n", m.lines / 1e3, m.part * 100.0, m.moves));
    }
    // how it went by how many others were on the clock as the move began
    out.push('\n');
    for k in 0..8 {
        let m = mean(moves.iter().filter(|m| m.others.iter().filter(|o| o.1 == Doing::Think).count() == k));
        if m.moves > 0 {
            out.push_str(&format!("{k} others on the clock as it began: {:>5.0},000 lines, {:>3.0}% of the chip ({} moves)\n", m.lines / 1e3, m.part * 100.0, m.moves));
        }
    }
    out
}
