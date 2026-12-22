use super::client::Client;
use super::serve::{in_a_match, listen, route, World};
use super::*;
use std::io::{BufRead, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MS: u64 = 1000;

/// A bot with the opponent in sight at `away` tiles (0: out of sight for long) and `ahead` hp up,
/// one clear best move, a weak opponent, its whole clock.
fn need(away: i64, ahead: i64) -> Need {
    Need { tick: 100, seen: away > 0, away: (away > 0).then_some(away), lost: Some(if away > 0 { 0 } else { 60 }), hp: Some([80 + ahead, 80]), gap: Some(0.9), asked_ms: 450.0, cap_ms: 450.0 }
}

fn router(fast: usize, bots: &[&str]) -> Router {
    let mut r = Router::new(Rules { fast, ..Rules::default() });
    for (i, b) in bots.iter().enumerate() {
        r.hear(i as u64 + 1, Say::Hi { bot: b.to_string() }, 0);
        r.hear(i as u64 + 1, Say::Match { id: format!("g{i}"), map: "arena-21".into(), opponent: "x".into() }, 0);
    }
    r
}

fn think(r: &mut Router, id: u64, n: Need, now: u64) -> Vec<Grant> {
    r.hear(id, Say::Think { n: now, most: 3, need: n }, now)
}

fn points(n: &Need) -> f64 {
    Rules::default().points(n, None).total()
}

// ---- Mike's rules, one by one ----------------------------------------------------------------

#[test]
fn close_by_comes_before_not_in_sight() {
    let (a, b) = (need(3, 0), need(0, 0));
    assert!(points(&a) > points(&b));
    // whoever asks first, one spare core ends up with the bot whose opponent is close
    for order in [[1u64, 2], [2, 1]] {
        let mut r = router(3, &["a", "b"]);
        for (k, id) in order.iter().enumerate() {
            think(&mut r, *id, if *id == 1 { a.clone() } else { b.clone() }, k as u64 * MS);
        }
        assert_eq!((r.cores(1), r.cores(2)), (2, 1));
    }
}

#[test]
fn even_or_behind_comes_before_twenty_ahead() {
    for away in [0, 3, 5, 8] {
        for b in [0, -10, -60] {
            assert!(points(&need(away, b)) > points(&need(away, 20)));
            for order in [[1u64, 2], [2, 1]] {
                let mut r = router(3, &["a", "b"]);
                for (k, id) in order.iter().enumerate() {
                    think(&mut r, *id, need(away, if *id == 1 { 20 } else { b }), k as u64 * MS);
                }
                assert_eq!((r.cores(1), r.cores(2)), (1, 2), "{away} tiles, b {b} hp");
            }
        }
    }
}

#[test]
fn an_idle_bot_frees_its_share() {
    let mut r = router(4, &["a", "b", "c", "d"]);
    for id in 1..=4 {
        think(&mut r, id, need(5, 0), id * MS);
    }
    assert_eq!([1, 2, 3, 4].map(|i| r.cores(i)), [1; 4]);
    // two of them stop: their cores go to the others
    r.hear(3, Say::Rest { n: 9 }, 10 * MS);
    r.hear(4, Say::Over, 11 * MS);
    assert_eq!([1, 2, 3, 4].map(|i| r.cores(i)), [2, 2, 0, 0]);
    // and go back when one starts again
    think(&mut r, 3, need(5, 0), 12 * MS);
    assert_eq!(r.cores(1) + r.cores(2) + r.cores(3), 4);
    assert!(r.cores(3) >= 1);
}

#[test]
fn the_small_signals_never_outweigh_one_of_mikes_rules() {
    let r = Rules::default();
    let small = r.unclear + r.dying + r.strong + r.clock;
    assert!(small < r.even, "{small}");
    assert!(small < r.sight[0] - r.lost, "{small}");
    // everything small for the one, nothing small for the other
    let loud = |n: Need| r.points(&Need { gap: None, hp: n.hp.map(|h| [h[0] - 60, h[1] - 60]), cap_ms: 0.0, ..n }, Some(3400.0)).total();
    assert!(points(&need(3, 0)) > loud(need(0, 0)));
    assert!(points(&need(3, 0)) > loud(need(3, 20)));
    assert!(points(&need(0, 0)) > loud(need(0, 20)));
}

#[test]
fn the_small_signals_decide_between_alike_bots() {
    let r = Rules::default();
    let base = need(4, 0);
    let p = |n: &Need, rating: f64| r.points(n, Some(rating)).total();
    assert!(p(&Need { gap: Some(0.02), ..base.clone() }, 2000.0) > p(&base, 2000.0));
    assert!(p(&Need { hp: Some([20, 20]), ..base.clone() }, 2000.0) > p(&base, 2000.0));
    assert!(p(&base, 3400.0) > p(&base, 2000.0));
    assert!(p(&Need { cap_ms: 200.0, ..base.clone() }, 2000.0) > p(&base, 2000.0));
}

#[test]
fn a_third_core_goes_only_where_it_beats_a_second_one() {
    // two spare, both close and even: one each
    let mut r = router(4, &["a", "b"]);
    think(&mut r, 1, need(3, 0), 0);
    assert_eq!(r.cores(1), 3, "alone, it gets all it can use");
    think(&mut r, 2, need(3, 0), MS);
    assert_eq!((r.cores(1), r.cores(2)), (2, 2));
    // the other out of sight and far ahead: both go to the first
    think(&mut r, 2, need(0, 40), 2 * MS);
    assert_eq!((r.cores(1), r.cores(2)), (3, 1));
}

#[test]
fn pondering_never_takes_a_core_from_a_bot_on_the_clock() {
    let mut r = router(4, &["a", "b"]);
    r.hear(1, Say::Ponder { n: 1, most: 3, ms: 500.0 }, 0);
    assert_eq!(r.cores(1), 3);
    think(&mut r, 2, need(0, 60), MS);
    assert_eq!((r.cores(1), r.cores(2)), (1, 3));
}

// ---- the sharing out -------------------------------------------------------------------------

#[test]
fn cores_are_taken_back_in_the_middle_of_a_move_and_the_cut_goes_out_first() {
    let mut r = router(3, &["a", "b"]);
    assert_eq!(think(&mut r, 1, need(0, 0), 0), vec![Grant { id: 1, n: 0, cores: 3, for_us: 550 * MS }]);
    let g = think(&mut r, 2, need(2, 0), 200 * MS);
    assert_eq!(g.iter().map(|g| (g.id, g.cores)).collect::<Vec<_>>(), vec![(1, 1), (2, 2)]);
    assert_eq!(g[0].for_us, 350 * MS);
    // the second ends: the first, still thinking, gets them back
    let g = r.hear(2, Say::Rest { n: 1 }, 300 * MS);
    assert_eq!(g.iter().find(|g| g.id == 1).map(|g| g.cores), Some(3));
}

#[test]
fn bots_that_do_not_report_keep_a_core() {
    let mut r = router(4, &["a"]);
    r.set_silent(2, 0);
    think(&mut r, 1, need(3, 0), MS);
    assert_eq!(r.cores(1), 2);
    let g = r.set_silent(4, 2 * MS);
    assert_eq!((g.len(), g[0].cores), (1, 1), "never less than its own core");
}

#[test]
fn a_bot_that_hangs_or_dies_leaves_nothing_behind() {
    let mut r = router(4, &["a", "b"]);
    think(&mut r, 1, need(3, 0), 0);
    think(&mut r, 2, need(0, 60), MS);
    assert_eq!((r.cores(1), r.cores(2)), (3, 1));
    // a says nothing more; b goes on moving
    assert!(r.expire(549 * MS).is_empty());
    think(&mut r, 2, need(0, 60), 549 * MS);
    let g = r.expire(550 * MS);
    assert_eq!((r.cores(1), r.cores(2)), (0, 3));
    assert_eq!(g.iter().map(|g| (g.id, g.cores)).collect::<Vec<_>>(), vec![(1, 1), (2, 3)]);
    // and one that dies in the middle of a move
    think(&mut r, 1, need(3, 0), 560 * MS);
    assert_eq!((r.cores(1), r.cores(2)), (3, 1));
    r.gone(1, 570 * MS);
    assert_eq!(r.cores(2), 3);
}

#[test]
fn with_no_fast_cores_to_give_everybody_plays_on_one() {
    let mut r = router(0, &["a", "b"]);
    assert_eq!(think(&mut r, 1, need(3, 0), 0)[0].cores, 1);
    assert_eq!(think(&mut r, 2, need(3, 0), 1)[0].cores, 1);
}

/// Months of play in a second: random bots that move, ponder, rest, hang, die and come back.
#[test]
fn whatever_the_bots_do_the_cores_add_up() {
    let mut x = 0x9e3779b97f4a7c15u64;
    let mut dice = move |n: u64| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x >> 11) % n
    };
    for fast in [1usize, 3, 4, 6] {
        let mut r = router(fast, &[]);
        let mut now = 0;
        let mut live: Vec<u64> = Vec::new();
        let mut told: HashMap<u64, (u64, usize)> = HashMap::new();
        let mut silent = 0;
        for step in 1..40_000u64 {
            now += dice(60) * MS;
            let mut grants = r.expire(now);
            let what = dice(100);
            let mut asker = None;
            if live.len() < 5 && what < 5 || live.is_empty() {
                r.hear(step, Say::Hi { bot: format!("b{step}") }, now);
                live.push(step);
            } else {
                let id = live[dice(live.len() as u64) as usize];
                if what < 7 {
                    live.retain(|k| *k != id);
                    told.remove(&id);
                    grants.extend(r.gone(id, now));
                } else if what < 9 {
                    silent = dice(3) as usize;
                    grants.extend(r.set_silent(silent, now));
                } else {
                    let need = Need { gap: (dice(2) == 0).then_some(dice(100) as f64 / 100.0), cap_ms: dice(500) as f64, ..need(dice(9) as i64, dice(120) as i64 - 60) };
                    let most = 1 + dice(4) as usize;
                    let say = match what {
                        9..=54 => Say::Think { n: step, most, need },
                        55..=84 => Say::Ponder { n: step, most, ms: dice(1500) as f64 },
                        85..=94 => Say::Rest { n: step },
                        _ => Say::Over,
                    };
                    if matches!(say, Say::Think { .. } | Say::Ponder { .. }) {
                        asker = Some(id);
                    }
                    grants.extend(r.hear(id, say, now));
                }
            }
            // every asker is answered, and nobody is told less than its own core
            assert!(asker.is_none_or(|a| grants.iter().any(|g| g.id == a && g.n == step)));
            for g in &grants {
                assert!(g.cores >= 1);
                told.insert(g.id, (g.n, g.cores));
            }
            let busy: Vec<u64> = live.iter().copied().filter(|id| r.doing(*id) != Doing::Rest).collect();
            let total: usize = live.iter().map(|id| r.cores(*id)).sum();
            assert!(busy.iter().all(|id| r.cores(*id) >= 1));
            assert!(total <= fast.saturating_sub(silent).max(busy.len()), "{total} of {fast} cores, {} at work, {silent} silent", busy.len());
            // what a bot at work was told last is what the router counts it as
            for id in &busy {
                assert_eq!(told[id].1, r.cores(*id));
            }
            // no core stays unused while a bot at work could use it, and no bot that ponders has a
            // second one while a bot on the clock could
            let could = |id: &u64, class: Doing| r.doing(*id) == class && r.cores(*id) < r.bots[id].most.min(r.rules.gain.len());
            let unused = fast.saturating_sub(silent + total);
            assert!(unused == 0 || !busy.iter().any(|id| could(id, Doing::Think) || could(id, Doing::Ponder)));
            assert!(!busy.iter().any(|id| could(id, Doing::Think)) || busy.iter().all(|id| r.doing(*id) != Doing::Ponder || r.cores(*id) == 1));
            r.done.clear();
        }
    }
}

#[test]
fn a_move_is_written_down_with_what_it_saw_and_got() {
    let mut r = router(3, &["a", "b"]);
    r.ratings.insert("x".into(), 2900.0);
    think(&mut r, 1, Need { gap: None, ..need(0, 0) }, 0);
    think(&mut r, 2, need(2, 0), 150 * MS);
    r.hear(1, Say::Ponder { n: 5, most: 3, ms: 1500.0 }, 450 * MS);
    r.hear(2, Say::Rest { n: 5 }, 600 * MS);
    r.hear(1, Say::Rest { n: 6 }, 700 * MS);
    r.hear(1, Say::Over, 800 * MS);
    let m = &r.done[0];
    assert_eq!((m.bot.as_str(), m.first, m.changes, m.think_us, m.ponder_us), ("a", 3, 1, 450 * MS, 250 * MS));
    // three cores for 150 ms, one for 300; pondering, one for 150 ms and three for 100
    assert_eq!((m.core_us, m.ponder_core_us), (750 * MS, 450 * MS));
    let v = m.to_json(1_000_000);
    assert_eq!((v["ts"].as_i64(), v["cores"].as_f64(), v["points"].as_f64(), v["seen"].as_bool()), (Some(1_000_000), Some(1.67), Some(80.0), Some(false)));
    // and what is written can be read back and shared out again, to the same end
    r.hear(2, Say::Over, 800 * MS);
    let moves: Vec<Moved> = r.done.iter().map(|m| replay::from_json(&m.to_json(0)).unwrap()).collect();
    let again = replay::run(&moves, r.rules.clone(), &[]);
    let of = |all: &[Moved], b: &str| all.iter().find(|m| m.bot == b).map(|m| (m.core_us, m.first, m.points.total())).unwrap();
    for b in ["a", "b"] {
        assert_eq!(of(&again, b), of(&r.done, b));
    }
}

#[test]
fn settings_come_from_the_fleets_file() {
    let r = Rules::from_json(&serde_json::json!({ "cores": { "fast": 6, "near": 2, "sight": [90, 50, 30], "gain": [1, 1.5], "even": 70, "ratings": [2000, 2500], "lead": -4 } }));
    assert_eq!((r.fast, r.near, r.sight, r.gain.len(), r.even, r.ratings, r.lead), (6, 2, [90.0, 50.0, 30.0], 2, 70.0, [2000.0, 2500.0], 20.0));
    assert_eq!(Rules::from_json(&serde_json::json!({})), Rules::default());
}

#[test]
fn who_is_in_a_match_is_read_with_care() {
    let names: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
    let row = |b: &str, ts: i64, on: bool| (b.to_string(), ts, serde_json::json!({ "flow": { "in_match": on } }));
    let now = 1_000_000;
    let rows = vec![row("*", now - 1000, false), row("a", now - 500, true), row("b", now - 500, false), row("c", now - 60_000, true)];
    assert_eq!(in_a_match(&names, &rows, now), vec!["a".to_string()]);
    // nobody knows: they all may be
    assert_eq!(in_a_match(&names, &rows, now + 30_000), names);
    assert_eq!(in_a_match(&names, &[], now), names);
}

// ---- the process and the bot's side, over a real socket --------------------------------------

struct Live {
    path: PathBuf,
    stop: Arc<AtomicBool>,
    world: Arc<Mutex<World>>,
    moves: Arc<Mutex<Vec<Moved>>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Live {
    fn start(name: &str) -> Live {
        let path = std::env::temp_dir().join(format!("cores-{name}-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Live::at(path)
    }
    fn at(path: PathBuf) -> Live {
        let listener = listen(&path).unwrap();
        let (stop, world, moves) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(World::default())), Arc::new(Mutex::new(Vec::new())));
        let (s, w, m) = (stop.clone(), world.clone(), moves.clone());
        let thread = std::thread::spawn(move || route(listener, w, |x, _| m.lock().unwrap().push(x), &|| s.load(SeqCst)));
        Live { path, stop, world, moves, thread: Some(thread) }
    }
    fn client(&self, bot: &str) -> (Client, Arc<AtomicUsize>) {
        let cores = Arc::new(AtomicUsize::new(99));
        let c = cores.clone();
        (Client::start(self.path.clone(), bot, Box::new(move |n| c.store(n, SeqCst))), cores)
    }
    fn end(&mut self) {
        self.stop.store(true, SeqCst);
        if let Some(t) = self.thread.take() {
            t.join().unwrap();
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.end();
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Waits (at most two seconds) for something to become true; how long it took.
fn soon(what: &str, f: impl Fn() -> bool) -> Duration {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(2), "never: {what}");
        std::thread::sleep(Duration::from_micros(100));
    }
    t.elapsed()
}

#[test]
fn a_bot_asks_is_answered_and_loses_the_cores_to_one_that_needs_them_more() {
    let live = Live::start("ask");
    live.world.lock().unwrap().rules = Some(Rules { fast: 3, ..Rules::default() });
    let ((a, on_a), (b, on_b)) = (live.client("a"), live.client("b"));
    assert_eq!((on_a.load(SeqCst), on_b.load(SeqCst)), (1, 1), "one core from the first moment");
    soon("both linked", || a.linked() && b.linked());
    a.game("g1", "arena-21", "x");
    b.game("g2", "arena-21", "y");
    std::thread::sleep(Duration::from_millis(250));
    a.think(3, &need(0, 0));
    soon("a has three", || on_a.load(SeqCst) == 3);
    b.think(3, &need(2, 0));
    soon("b has two and a is back on one", || on_b.load(SeqCst) == 2 && on_a.load(SeqCst) == 1);
    b.rest();
    soon("a has three again", || on_a.load(SeqCst) == 3);
    assert_eq!(on_b.load(SeqCst), 1);
    a.ponder(3, 1500);
    soon("a ponders on three", || on_a.load(SeqCst) == 3);
    let line = a.over();
    assert_eq!(on_a.load(SeqCst), 1);
    assert!(line["average"].as_f64().unwrap() > 1.0, "{line}");
    assert_eq!((line["asked"].as_u64(), line["router_lost"].as_u64(), line["router"].as_bool()), (Some(1), Some(0), Some(true)));
    soon("both moves are written down", || live.moves.lock().unwrap().len() == 1);
    assert_eq!(live.moves.lock().unwrap()[0].opponent, "x");
}

#[test]
fn asking_takes_far_less_than_a_millisecond_with_and_without_a_router() {
    let mut live = Live::start("fast");
    let (c, on) = live.client("a");
    soon("linked", || c.linked());
    let time = |c: &Client| {
        let mut all: Vec<Duration> = (0..2000)
            .map(|_| {
                let t = Instant::now();
                c.think(3, &need(3, 0));
                let took = t.elapsed();
                std::thread::sleep(Duration::from_micros(200));
                took
            })
            .collect();
        all.sort();
        (all[1000], all[1980])
    };
    let with = time(&c);
    soon("answered", || on.load(SeqCst) > 1);
    // the router is stopped without a word: the bot is on one core again, and goes on
    live.end();
    soon("one core", || on.load(SeqCst) == 1 && !c.linked());
    let without = time(&c);
    eprintln!("asking: with a router {with:?} (half of the asks), {:?} (99%); without {:?}, {:?}", with.1, without.0, without.1);
    assert!(with.0 < Duration::from_micros(500) && without.0 < Duration::from_micros(500));
    assert_eq!(on.load(SeqCst), 1);
}

#[test]
fn a_router_that_comes_back_is_found_again_and_told_the_match() {
    let mut live = Live::start("back");
    let (c, on) = live.client("a");
    soon("linked", || c.linked());
    c.game("g7", "arena-21", "songbirdx_com");
    live.end();
    soon("on its own", || !c.linked());
    let live = Live::at(live.path.clone());
    soon("linked again", || c.linked());
    std::thread::sleep(Duration::from_millis(250));
    c.think(3, &need(3, 0));
    soon("answered", || on.load(SeqCst) == 3);
    assert_eq!(c.over()["router_lost"].as_u64(), Some(1));
    soon("written down", || live.moves.lock().unwrap().first().is_some_and(|m| m.match_id == "g7" && m.opponent == "songbirdx_com"));
}

/// A router that takes the call and then says nothing (hung), and one that never reads at all.
#[test]
fn a_router_that_hangs_costs_the_bot_nothing_but_the_extra_cores() {
    let path = std::env::temp_dir().join(format!("cores-hung-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
    let on = Arc::new(AtomicUsize::new(99));
    let o = on.clone();
    let c = Client::start(path.clone(), "a", Box::new(move |n| o.store(n, SeqCst)));
    let (mut s, _) = listener.accept().unwrap();
    soon("linked", || c.linked());
    // an answer with 60 ms left on it, and then silence: the cores go back by themselves
    c.think(3, &need(3, 0));
    s.write_all(b"{\"n\":1,\"cores\":3,\"ms\":60}\n").unwrap();
    soon("three", || on.load(SeqCst) == 3);
    let t = soon("back to one", || on.load(SeqCst) == 1);
    assert!(t < Duration::from_millis(150), "{t:?}");
    // an answer to an older question, rubbish, and half a line change nothing
    c.think(3, &need(3, 0));
    s.write_all(b"{\"n\":1,\"cores\":3,\"ms\":500}\nrubbish\n{\"n\":2,\"cor").unwrap();
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(on.load(SeqCst), 1);
    s.write_all(b"es\":2,\"ms\":500}\n").unwrap();
    soon("two", || on.load(SeqCst) == 2);
    // it never reads: the socket fills up, and no ask waits for it
    let mut worst = Duration::ZERO;
    for _ in 0..5000 {
        let t = Instant::now();
        c.think(3, &need(3, 0));
        worst = worst.max(t.elapsed());
    }
    eprintln!("5,000 asks to a router that never reads: the slowest {worst:?}");
    assert!(worst < Duration::from_millis(50), "{worst:?}");
    assert_eq!(on.load(SeqCst), 1);
    let _ = std::fs::remove_file(&path);
}

/// Bots that send rubbish, half lines, too much, or never read their answers, beside one that behaves.
#[test]
fn a_bad_bot_does_not_hold_up_the_others() {
    let live = Live::start("bad");
    live.world.lock().unwrap().rules = Some(Rules { fast: 4, ..Rules::default() });
    let (good, on) = live.client("good");
    soon("linked", || good.linked());
    let mut rude = UnixStream::connect(&live.path).unwrap();
    rude.write_all(b"\n\nnot json\n{\"t\":\"think\"}\n{\"t\":\"hi\",\"bot\":\"rude\"}\n{\"t\":\"dance\"}\n{\"t\":\"think\",\"n\":1,\"most\":3,\"cap\":1e300}\n{\"t\":\"thi").unwrap();
    let mut long = UnixStream::connect(&live.path).unwrap();
    let _ = long.write_all(&vec![b'x'; 300_000]);
    // one that asks for ever and never reads
    let mut deaf = UnixStream::connect(&live.path).unwrap();
    let _ = deaf.set_write_timeout(Some(Duration::from_millis(200)));
    let _ = deaf.write_all(b"{\"t\":\"hi\",\"bot\":\"deaf\"}\n");
    for n in 0..20_000 {
        if deaf.write_all(format!("{{\"t\":\"think\",\"n\":{n},\"most\":3,\"cap\":450}}\n").as_bytes()).is_err() {
            break;
        }
    }
    let mut worst = Duration::ZERO;
    for _ in 0..50 {
        good.think(3, &need(2, 0));
        worst = worst.max(soon("answered", || on.load(SeqCst) >= 2));
        std::thread::sleep(Duration::from_millis(2));
    }
    eprintln!("answers beside three bad bots: the slowest {worst:?}");
    assert!(worst < Duration::from_millis(100));
    // the long line's connection was closed on it
    let _ = long.set_read_timeout(Some(Duration::from_secs(1)));
    assert!(matches!(long.read(&mut [0u8; 16]), Ok(0) | Err(_)));
}

#[test]
fn one_router_at_a_time_and_a_dead_ones_socket_is_taken_over() {
    let mut live = Live::start("one");
    assert!(listen(&live.path).is_err());
    let mut s = UnixStream::connect(&live.path).unwrap();
    s.write_all(b"{\"t\":\"status\"}\n").unwrap();
    let mut line = String::new();
    std::io::BufReader::new(s).read_line(&mut line).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&line).unwrap()["fast"].as_u64(), Some(4));
    live.end();
    assert!(live.path.exists());
    assert!(listen(&live.path).is_ok());
}

/// A bot's process is killed in the middle of a move (its socket closes): the others have its
/// cores within a few milliseconds.
#[test]
fn a_bot_that_is_killed_frees_its_cores_at_once() {
    let live = Live::start("kill");
    let (b, on) = live.client("b");
    soon("linked", || b.linked());
    let mut a = UnixStream::connect(&live.path).unwrap();
    a.write_all(b"{\"t\":\"hi\",\"bot\":\"a\"}\n{\"t\":\"think\",\"n\":1,\"most\":3,\"seen\":true,\"away\":1,\"hp\":[50,90],\"cap\":9000}\n").unwrap();
    std::thread::sleep(Duration::from_millis(50));
    b.think(3, &Need { cap_ms: 5000.0, ..need(0, 60) });
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(on.load(SeqCst), 1);
    drop(a);
    let t = soon("b has them", || on.load(SeqCst) == 3);
    eprintln!("cores of a dead bot passed on after {t:?}");
    assert!(t < Duration::from_millis(50));
}
