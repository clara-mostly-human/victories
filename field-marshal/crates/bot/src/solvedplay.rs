//! The bot that plays from the solved positions (`store_miss` "live").
//!
//! With the opponent in sight, every tick we can act on:
//! 1. the position is looked up in the store, deepest answer first (`solved::Book`). The solved
//!    turns are played by their odds. Where the answer says which other turns are exactly as
//!    good, the network chooses among them: the live solve below, over those turns only;
//! 2. a position the store does not have is solved here and now over two to three ticks with the
//!    network judging where they end (`netsolve`), within the usual time for a turn;
//! 3. it goes on the list of misses, with the whole situation, for the solver (`grow3
//!    --situations`), whose answers `storeadd` puts into the store. A store replaced on disk is
//!    taken up while the bot plays.
//!
//! With the opponent out of sight none of this applies, since a solved answer knows where both
//! stand: those ticks are the learned search's over its guesses, and are counted apart.
//!
//! The solver keeps the first best turn it finds, so an answer nobody has listed the equal turns
//! of, of one turn and worth nothing, only says that nothing need be lost. The live solve chooses
//! then too, and its turn is played unless the solver shows within a few ticks that it loses hp.

use crate::netsolve::{solve, Asked, Solve};
use crate::policy::Playbook;
use crate::solved::{Book, Choice, Found};
use crate::storeplay::{draw, note_miss, solver};
use crate::worked::Saver;
use crate::tracker::Tracker;
use serde_json::json;
use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc::channel;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use victris_engine::turn::RawTurn;
use victris_engine::{Engine, State};

/// Ticks over which a turn chosen in place of an answer worth nothing is checked to lose nothing,
/// and the time kept for that.
const CHECK: u32 = 4;
const CHECK_MS: u64 = 120;

pub struct Play {
    pub turn: RawTurn,
    pub worth: f64,
    /// store: the solved turns; store-equal: the network's choice among the equally good;
    /// store-free: its choice where nothing is at stake; solve: not in the store, solved live
    pub note: &'static str,
    pub reads: u32,
    /// what the opponent is expected to do, in thousandths
    pub theirs: Vec<(RawTurn, u32)>,
}

/// What decided the ticks of this process, for the arena.
#[derive(Default)]
struct Counts {
    by: BTreeMap<String, u64>,
    ms: BTreeMap<&'static str, Vec<f32>>,
    deep: BTreeMap<(u32, usize), u64>,
    /// found in the store, by ticks
    held: BTreeMap<u32, u64>,
    looks: Vec<f32>,
    refused: u64,
    /// live solves by the ticks the exact solver got to beside them, and how many turns it changed
    exact: BTreeMap<u32, u64>,
    changed: u64,
    /// `guide`, a tick each: length of a line, share past 5 ticks, turns left of ours and theirs, all of them;
    /// and positions inside the tree by ticks ahead: looked up, found, solved, gone on with from an earlier search
    guided: Vec<[f64; 6]>,
    inside: [[u64; 16]; 4],
    /// `store_guide_hidden`, ticks out of sight: how many ticks deep the guesses were solved, by their place, and turns changed
    unseen: [BTreeMap<u32, u64>; 3],
    moved: u64,
    /// offline only: in sight, but the believed position is another than the true one
    wrong: [u64; 2],
}

static COUNTS: Mutex<Option<Counts>> = Mutex::new(None);

fn count(f: impl FnOnce(&mut Counts)) {
    f(COUNTS.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert_with(Counts::default));
}

/// A tick out of sight with the solver at the guesses (`guide::refuse`): what it said, and whether the turn is another for it.
pub fn hidden(words: &[crate::guide::Word], moved: bool) {
    count(|c| {
        c.moved += moved as u64;
        words.iter().zip(&mut c.unseen).for_each(|(w, u)| *u.entry(w.ticks).or_default() += 1);
    });
}

/// The shares of the decided ticks, and the time they took.
pub fn line() -> Option<String> {
    let mut all = COUNTS.lock().unwrap_or_else(|p| p.into_inner());
    let c = all.as_mut()?;
    let n: u64 = c.by.values().sum();
    let at = |l: &mut Vec<f32>, q: f32| {
        l.sort_by(f32::total_cmp);
        l.get(((l.len() - 1) as f32 * q) as usize).copied().unwrap_or(0.0)
    };
    let mut out = String::new();
    if !c.unseen[0].is_empty() {
        out += &format!("out of sight, guesses solved (ticks deep: times), the likeliest first: {:?}; turns changed {}\n", c.unseen, c.moved);
        if n == 0 {
            return Some(out.trim_end().to_string());
        }
    }
    out += &format!("solved play, {n} turns decided:\n");
    for (k, v) in &c.by {
        out += &format!("  {k:<34} {v:>6}  {:>5.1}%\n", 100.0 * *v as f64 / n as f64);
    }
    out += &format!("  answers found by ticks solved: {:?}\n", c.held);
    if !c.looks.is_empty() {
        out += &format!("  a lookup: {:.3} ms in the middle, {:.3} ms at the 99th of 100\n", at(&mut c.looks, 0.5), at(&mut c.looks, 0.99));
    }
    for (k, l) in c.ms.iter_mut() {
        out += &format!("  time of {k}: {:.0} ms in the middle, {:.0} ms at the 90th of 100, {:.0} ms at the most\n", at(l, 0.5), at(l, 0.9), at(l, 1.0));
    }
    let deep: Vec<String> = c.deep.iter().map(|((d, w), n)| format!("{d} ticks with {w} turns: {n}")).collect();
    out += &format!("  live solves by where they got: {}\n", deep.join(", "));
    if !c.exact.is_empty() {
        out += &format!("  the exact solver beside them got to (ticks: solves) {:?} and changed {} turns\n", c.exact, c.changed);
    }
    if !c.guided.is_empty() {
        let n = c.guided.len() as f64;
        let mean = |k: usize| c.guided.iter().map(|g| g[k]).sum::<f64>() / n;
        let mid = |k: usize| {
            let mut l: Vec<f64> = c.guided.iter().map(|g| g[k]).collect();
            l.sort_by(f64::total_cmp);
            l[l.len() / 2]
        };
        out += &format!("  searches with the solver beside them: {n}; a line {:.2} ticks on average, {:.0}% of them past 5; turns left ours {} of {} in the middle, theirs {} of {}\n", mean(0), 100.0 * mean(1), mid(2), mid(4), mid(3), mid(5));
        for (k, name) in ["looked up", "found in the store", "solved", "started from an earlier one"].iter().enumerate() {
            out += &format!("  positions inside the search {name}, a move, by ticks ahead: {}\n", c.inside[k][..13].iter().map(|v| format!("{:.2}", *v as f64 / n)).collect::<Vec<_>>().join(" "));
        }
    }
    out += &format!("  turns refused because the solver showed they lose hp: {}; in sight, {} of {} believed positions were not the true one", c.refused, c.wrong[0], c.wrong[1]);
    Some(out)
}

thread_local! {
    /// `store_miss` "guide": what is to be written of the tick the search is deciding, and by what
    /// name it is counted
    static PENDING: std::cell::RefCell<Option<(serde_json::Value, String)>> = const { std::cell::RefCell::new(None) };
    /// the turns the store left us for it, all of them equally good
    static AMONG: std::cell::RefCell<Option<Vec<RawTurn>>> = const { std::cell::RefCell::new(None) };
}

/// The turns the search has to choose among at the root, where the store has named them.
pub fn among() -> Option<Vec<RawTurn>> {
    AMONG.with(|a| a.borrow_mut().take())
}

/// A tick the search decided with the solver beside it (`guide`): counted, and what it did kept.
fn guided(t: &Tracker, s: &State, pb: &Playbook, mut line: serde_json::Value, name: String) {
    crate::policy::LAST_GUIDED.with(|l| {
        let Some(g) = l.borrow_mut().take() else { return };
        let (lines, depth) = g.depth();
        let past: u64 = g.lengths.iter().skip(6).sum();
        line["lines"] = json!(lines);
        line["depth"] = json!((depth * 100.0).round() / 100.0);
        line["past5"] = json!((past as f64 / lines.max(1) as f64 * 1e3).round() / 1e3);
        let Some(k) = g.said else { return };
        line["root"] = json!(k.root.iter().map(|r| json!([r.ticks, r.at.round(), r.of, r.left, (r.worth * 1e3).round() / 1e3])).collect::<Vec<_>>());
        line["found"] = json!(g.found);
        line["recalled"] = json!(g.recalled);
        line["solved"] = json!(k.solved);
        count(|c| {
            *c.exact.entry(k.root.last().map_or(0, |r| r.ticks)).or_default() += 1;
            c.guided.push([depth, past as f64 / lines.max(1) as f64, k.root.last().map_or(0, |r| r.left[0]) as f64, k.root.last().map_or(0, |r| r.left[1]) as f64, k.root.last().map_or(0, |r| r.of[0]) as f64, k.root.last().map_or(0, |r| r.of[1]) as f64]);
            for i in 0..16 {
                c.inside[0][i] += g.found[i][0];
                c.inside[1][i] += g.found[i][1];
                c.inside[2][i] += k.solved[i] as u64;
                c.inside[3][i] += g.recalled[i];
            }
        });
    });
    count(|c| *c.by.entry(name).or_default() += 1);
    tell(t, s, pb, line);
}

/// A tick the learned search or a hand rule decided: with the opponent out of sight, or where
/// nothing here had an answer.
pub fn others(t: &Tracker, s: &State, seen: bool, note: &str, pb: &Playbook) {
    AMONG.with(|a| a.borrow_mut().take());
    if let Some((line, name)) = PENDING.with(|p| p.borrow_mut().take()) {
        return guided(t, s, pb, line, name);
    }
    count(|c| *c.by.entry(format!("{}{note}", if seen { "in sight, search: " } else { "hidden: " })).or_default() += 1);
    tell(t, s, pb, json!({ "by": if seen { "search" } else { "hidden" }, "note": note }));
}

/// One line a tick for the list of misses: enough to see later what followed.
fn tell(t: &Tracker, s: &State, pb: &Playbook, mut line: serde_json::Value) {
    if pb.store_misses.is_empty() {
        return;
    }
    let (me, o) = (t.me, line.as_object_mut().unwrap());
    o.insert("map".into(), json!(t.engine.map.name));
    o.insert("g".into(), json!(format!("s{}", t.seed)));
    o.insert("t".into(), json!(s.tick));
    o.insert("x".into(), json!(me));
    o.insert("hp".into(), json!([s.fighters[me].hp, s.fighters[1 - me].hp]));
    note_miss(&pb.store_misses, line.to_string());
}

/// The stores this process has open, by path and depths.
pub fn book(pb: &Playbook) -> Option<&'static Book> {
    type Kept = HashMap<(String, u32, u32), Option<&'static Book>>;
    static ALL: Mutex<Option<Kept>> = Mutex::new(None);
    if pb.store_path.is_empty() {
        return None;
    }
    let mut all = ALL.lock().unwrap_or_else(|p| p.into_inner());
    *all.get_or_insert_with(HashMap::new).entry((pb.store_path.clone(), pb.store_least, pb.store_depth)).or_insert_with(|| match Book::open(&pb.store_path, pb.store_least, pb.store_depth) {
        Ok(b) => Some(Box::leak(Box::new(b))),
        Err(e) => {
            eprintln!("store {} cannot be used: {e}", pb.store_path);
            None
        }
    })
}

/// The other's turns by a solve: its mix, with a part spread over those that are nearly as good.
fn expected(mix: &[(RawTurn, f32)], rated: &[(RawTurn, f64)]) -> Vec<(RawTurn, u32)> {
    let top = rated.first().map_or(0.0, |r| r.1);
    let near: Vec<(RawTurn, f64)> = rated.iter().map(|r| (r.0, ((r.1 - top) / 0.03).exp())).filter(|r| r.1 > 0.02).collect();
    let sum: f64 = near.iter().map(|r| r.1).sum();
    let part = if near.is_empty() { 0.0 } else { 0.4 };
    let mut out: Vec<(RawTurn, u32)> = Vec::new();
    let mut put = |t: RawTurn, v: f64| {
        let v = (v * 1000.0).round() as u32;
        match out.iter_mut().find(|o| o.0 == t) {
            Some(o) => o.1 += v,
            None if v > 0 => out.push((t, v)),
            None => {}
        }
    };
    mix.iter().for_each(|m| put(m.0, (1.0 - part) * m.1 as f64));
    near.iter().for_each(|r| put(r.0, part * r.1 / sum));
    out
}

/// Part of a turn's time that is kept for holding the chosen turn against the exact solver.
const KEPT: f64 = 0.25;
/// Turns asked about at most.
const ASKED: usize = 6;

/// A live solve held against the exact solver.
pub struct Checked {
    pub solve: Option<Solve>,
    /// the turn to play
    pub turn: RawTurn,
    /// ticks the exact solver got to, its worth, and what each turn asked about gives up there
    pub depth: u32,
    pub worth: f64,
    pub gives: Vec<(RawTurn, f64)>,
}

/// The live solve (`netsolve`) on all threads but one, and the exact solver for hp alone on that
/// one. The network sees far but the solve weighs only the replies it likes; the exact solver
/// weighs every reply over its few ticks. So the live solve's turn is played (by its odds, `u`),
/// unless the exact solver shows it gives up more than `store_check_hp`: then the next best that
/// does not, and if there is none the exact solver's own.
pub fn checked(e: &Engine, net: &victris_engine::pvnet::PvNet, s: &State, me: usize, pb: &Playbook, started: Instant, cap: u64, u: f64, game: i64) -> Checked {
    let end = started + Duration::from_millis(cap);
    let half = started + Duration::from_millis((cap as f64 * (1.0 - KEPT)) as u64);
    let threads = (pb.tree_pv_threads.max(1) as usize).saturating_sub(1).max(1);
    let (give, take) = channel::<Vec<RawTurn>>();
    let (tell, told) = channel::<Exact>();
    // (a thread that is not waited for past the end: a single step of the solver can take a while)
    let (e_, s_, ticks, hp) = (solver::lasting(e), *s, pb.store_check_ticks, pb.store_check_hp);
    let saver = Saver::by(e, pb, game, me);
    std::thread::spawn(move || {
        let left = |to: Instant| to.saturating_duration_since(Instant::now()).as_secs_f64();
        let mut x = solver::Live::new(e_, &s_, me, left(half), None, false).save_to(&saver);
        let got = x.solve(ticks);
        let list = take.recv().unwrap_or_default();
        let Some(got) = got else { return };
        let (depth, worth, worths) = (got.depth, got.worth, got.worths.clone());
        let _ = tell.send(Exact::Solved(got));
        for t in list {
            // (where the answer takes too long, over a tick less: far quicker, and still exact)
            x.go_on(left(end) * 0.6);
            let g = x.gives_up(depth, t, worth).or_else(|| {
                x.go_on(left(end));
                x.gives_up(depth - 1, t, *worths.get((depth as usize).checked_sub(2)?)?)
            });
            let Some(g) = g else { break };
            let _ = tell.send(Exact::Gives(t, g));
            if g <= hp {
                break;
            }
        }
    });
    let g = solve(e, net, s, me, &Asked { among: None, until: half, threads, most: pb.store_live_ticks });
    let mut list: Vec<RawTurn> = Vec::new();
    if let Some(g) = &g {
        list.push(drawn(&g.mix, u));
        for t in g.mix.iter().map(|m| m.0).chain(g.rated.iter().map(|r| r.0)) {
            if list.len() < ASKED && !list.contains(&t) {
                list.push(t);
            }
        }
    }
    let first = list.first().copied();
    let _ = give.send(list);
    let (mut got, mut gives) = (None, Vec::new());
    // (it closes the channel when it is done)
    while let Ok(m) = told.recv_timeout(end.saturating_duration_since(Instant::now())) {
        match m {
            Exact::Solved(x) => got = Some(x),
            Exact::Gives(t, g) => gives.push((t, g)),
        }
    }
    let turn = match (gives.last(), &got) {
        // the last asked about is the first that holds
        (Some((t, g)), _) if *g <= hp => *t,
        // none does: the solver's own
        (Some(_), Some(x)) if !x.mix.is_empty() => drawn(&x.mix, u),
        // not settled in time
        _ => first.unwrap_or(RawTurn::IDLE),
    };
    Checked { solve: g, turn, depth: got.as_ref().map_or(0, |x| x.depth), worth: got.as_ref().map_or(0.0, |x| x.worth), gives }
}

/// What the exact solver tells while the live solve goes on.
enum Exact {
    Solved(solver::Solved),
    Gives(RawTurn, f64),
}

/// The turn for `s`, what we believe with the opponent in sight. None: the learned search's.
pub fn play(t: &Tracker, s: &State, pb: &Playbook, started: Instant, truth: Option<&State>) -> Option<Play> {
    let (e, me): (&Engine, usize) = (&t.engine, t.me);
    let net = crate::policy::pv_net(&format!("{}/{}.json", pb.tree_pv_dir, e.map.name));
    let store = book(pb);
    let look = Instant::now();
    let found: Option<Found> = store.and_then(|b| b.find(e, s, me).or_else(|| b.find(e, &t.other_case()?, me)));
    let took = look.elapsed().as_secs_f32() * 1e3;
    count(|c| {
        c.looks.push(took);
        if let Some(t) = truth {
            c.wrong[1] += 1;
            c.wrong[0] += (solver::look(e, t, me, pb.store_depth).0 != solver::look(e, s, me, pb.store_depth).0) as u64;
        }
        if let Some(f) = &found {
            *c.held.entry(f.depth).or_default() += 1;
        }
    });
    let u = draw(t.seed, s.tick, me);
    let cap = t.think_cap_ms(pb.store_solve_ms);
    let live = |among: Option<&[RawTurn]>, spare: u64| -> Option<Solve> {
        let ask = Asked { among, until: started + Duration::from_millis(cap.saturating_sub(spare).max(20)), threads: pb.tree_pv_threads.max(1) as usize, most: pb.store_live_ticks };
        solve(e, net?, s, me, &ask)
    };
    let ms = |from: Instant| from.elapsed().as_secs_f32() * 1e3;
    // what the store says of the other's turns, for where it will be if it steps out of sight
    let theirs = |mix: Option<&Solve>| match (store.and_then(|b| b.find(e, s, 1 - me)), mix) {
        (_, Some(g)) => expected(&g.theirs, &g.their_rated),
        (Some(f), None) => expected(&f.mix, &[]),
        (None, None) => Vec::new(),
    };
    if pb.store_miss == "guide" {
        let (note, among) = match found.as_ref().map(|f| f.choice()) {
            Some(Choice::Drawn) => {
                let f = found?;
                count(|c| *c.by.entry(format!("in sight, store: {} ticks", f.depth)).or_default() += 1);
                tell(t, s, pb, json!({ "by": "store", "d": f.depth, "worth": f.worth }));
                return Some(Play { turn: f.draw(u), worth: f.worth as f64, note: "store", reads: 0, theirs: theirs(None) });
            }
            Some(Choice::Among(l)) => ("store-equal", Some(l)),
            Some(Choice::Free { .. }) => ("store-free", None),
            None => ("solve", None),
        };
        let mut line = json!({ "by": note });
        match &found {
            Some(f) => (line["d"], line["worth"]) = (json!(f.depth), json!(f.worth)),
            None if !pb.store_misses.is_empty() => {
                line["state"] = crate::situation::to_json(e, s);
                line["key"] = json!(store.map(|b| b.keys(e, s, me)).unwrap_or_default().first().map(|k| format!("{:032x}", k.1)));
            }
            None => {}
        }
        let name = if let Some(f) = &found { format!("in sight, {note}: {} ticks", f.depth) } else { "in sight, solver and search".into() };
        AMONG.with(|a| *a.borrow_mut() = among);
        PENDING.with(|p| *p.borrow_mut() = Some((line, name)));
        return None;
    }
    if let Some(f) = found {
        let (among, note) = match f.choice() {
            Choice::Drawn => (None, "store"),
            Choice::Among(l) => (Some(Some(l)), "store-equal"),
            Choice::Free { .. } => (Some(None), "store-free"),
        };
        let unsure = f.choice() == Choice::Free { known: false };
        let from = Instant::now();
        let chosen = among.and_then(|l| live(l.as_deref(), if unsure { CHECK_MS } else { 0 }));
        let mut play = Play { turn: f.draw(u), worth: f.worth as f64, note, reads: 0, theirs: Vec::new() };
        if let Some(g) = &chosen {
            let mut l = vec![drawn(&g.mix, u)];
            l.extend(g.rated.iter().map(|r| r.0).filter(|t| *t != l[0]).take(5).collect::<Vec<_>>());
            play.turn = l[0];
            if unsure {
                // (the time for these questions is counted from the first of them)
                let left = (started + Duration::from_millis(cap)).saturating_duration_since(Instant::now());
                let mut exact = solver::Live::new(e, s, me, left.as_secs_f64(), None, false).save_to(&Saver::by(e, pb, t.seed, me));
                let d = CHECK.min(f.depth);
                let good = l.iter().find(|t| {
                    let holds = exact.holds_turn(**t, d, f.worth as f64 - 0.01) != Some(false);
                    count(|c| c.refused += !holds as u64);
                    holds
                });
                play.turn = good.copied().unwrap_or_else(|| f.draw(u));
            }
            play.reads = g.reads as u32;
            count(|c| c.ms.entry("choosing among equal turns").or_default().push(ms(from)));
        } else {
            play.note = "store";
        }
        play.theirs = theirs(chosen.as_ref());
        count(|c| *c.by.entry(format!("in sight, {}: {} ticks", play.note, f.depth)).or_default() += 1);
        tell(t, s, pb, json!({ "by": play.note, "d": f.depth, "worth": f.worth }));
        return Some(play);
    }
    let from = Instant::now();
    let mut line = json!({ "by": "solve" });
    let (got, turn) = if pb.store_check_ticks > 0 && net.is_some() {
        let k = checked(e, net?, s, me, pb, started, cap, u, t.seed);
        count(|c| {
            *c.exact.entry(k.depth).or_default() += 1;
            c.changed += (k.gives.len() > 1 || k.gives.last().is_some_and(|g| g.1 > pb.store_check_hp)) as u64;
        });
        line["exact"] = json!([k.depth, (k.worth * 1e3).round() / 1e3, k.gives.iter().map(|g| (g.1 * 100.0).round() / 100.0).collect::<Vec<_>>()]);
        (k.solve, Some(k.turn))
    } else {
        (live(None, 0), None)
    };
    line["ms"] = json!(ms(from).round());
    if !pb.store_misses.is_empty() {
        line["state"] = crate::situation::to_json(e, s);
        line["key"] = json!(store.map(|b| b.keys(e, s, me)).unwrap_or_default().first().map(|k| format!("{:032x}", k.1)));
    }
    let Some(g) = got else {
        line["by"] = json!("search");
        tell(t, s, pb, line);
        count(|c| *c.by.entry("in sight, not solved in time".into()).or_default() += 1);
        return None;
    };
    (line["d"], line["net"]) = (json!(g.depth), json!((g.worth * 1e4).round() / 1e4));
    tell(t, s, pb, line);
    count(|c| {
        *c.by.entry("in sight, solved live".into()).or_default() += 1;
        *c.deep.entry((g.depth, g.wide)).or_default() += 1;
        c.ms.entry("a live solve").or_default().push(ms(from));
    });
    Some(Play { turn: turn.unwrap_or_else(|| drawn(&g.mix, u)), worth: g.worth, note: "solve", reads: g.reads as u32, theirs: theirs(Some(&g)) })
}

fn drawn(mix: &[(RawTurn, f32)], u: f64) -> RawTurn {
    let mut left = u * mix.iter().map(|m| m.1 as f64).sum::<f64>();
    for (t, p) in mix {
        left -= *p as f64;
        if left <= 0.0 {
            return *t;
        }
    }
    mix.last().map_or(RawTurn::IDLE, |m| m.0)
}
