//! Two searches against each other in whole games with no clock, their networks on the GPU:
//!   matchgpu MAP A.json B.json FIRST PAIRS THREADS A_SETTING B_SETTING OUT.jsonl
//! SETTING: LINES:WAY, LINES the new lines a move, whatever stays of the tree from the move before. WAY: `cpu` (the search on
//! the processor, one line at a time, as matchcpu has it) or how many batches are out at once, then letters with a number each:
//!   w lines waiting (2048)      f least positions of a batch while there are lines to walk (1)    k pairs worked out ahead (1)
//!   t lines that go down together (0)    a how often a stopped line goes on (0)    d lines on their way down at once (6)
//!   x lines a position must expect for anything to be worked out ahead of it (0)    c weight of the shares (the bots')
//!   g how fast that grows with the lines (0)    r room in the store, positions (500000)
//!   j all ways to a position share it (0; 1: joined; 2: and hand on the average of all its lines)
//! As in 142000:2w2048f512t16g0.3. One game a thread, all threads on one GPU. Start number N is always the same start with the same
//! draws, the same as in matchcpu; every start is played twice, seats swapped. Both sides see where both fighters are. Shots
//! round corners and off one wall and led shots on maps with walls (LIVE=0 leaves them out). One line of OUT a finished game, for
//! matchsum.py; run it again with the same OUT and it goes on where it stopped.
//! In the environment: STOP_AFTER=120 stops after so many seconds, whatever is still being played, and says how fast it went;
//! GPUSEARCH_SIDE=1: batches side by side on the GPU; ALIKE=1: A plays both seats, B searches the same positions, and the end says
//! which part of B's lines went elsewhere than A's at the root, and how often B would have played another turn (nothing goes to OUT).
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{outcome, pick, PvConfig, Rng, Search};
use victris_engine::state::{FState, State};
use victris_engine::{Engine, RawTurn};
use victris_gpusearch::flow::{open, Chip, Flow, FlowHow, Lead, Not};
use victris_gpusearch::Tables;

/// What of the settings is not in `FlowHow`.
#[derive(Clone, Copy)]
struct Way {
    lines: u32,
    /// None: on the processor
    how: Option<(FlowHow, usize)>,
    few: u32,
    least: f32,
}
fn way(s: &str, cfg: &PvConfig) -> Way {
    let (lines, w) = s.split_once(':').expect("a setting is LINES:WAY");
    let lines = lines.parse().expect("the lines a move");
    if w == "cpu" {
        return Way { lines, how: None, few: 1, least: 0.0 };
    }
    let mut v = [2048.0, 1.0, 1.0, 0.0, 0.0, 6.0, 0.0, cfg.c, 0.0, 500_000.0, 0.0];
    let (mut what, mut out) = (None, 0);
    for p in w.split_inclusive(|c: char| c.is_alphabetic()) {
        let n: f32 = p.trim_end_matches(char::is_alphabetic).parse().expect("a number in a way");
        match what { None => out = n as usize, Some(i) => v[i] = n }
        what = p.chars().last().filter(|c| c.is_alphabetic()).map(|c| "wfktadxcgrj".find(c).expect("a letter of a way"));
    }
    let how = FlowHow { most: v[0] as u32, kids: v[2] as u32, together: v[3] as u32, again: v[4] as u32, walkers: v[5] as u32, c: v[7], grow: v[8], join: v[10] as u32, ..FlowHow::with_room(v[9] as u32) };
    Way { lines, how: Some((how, out)), few: v[1] as u32, least: v[6] }
}

enum By<'a> {
    Cpu(Box<Search<'a>>, u32),
    /// (.. whether its tree is of the game as it stands)
    Gpu(Box<Flow<Box<dyn Chip + Send>>>, u32, usize, bool),
}
/// Seconds this thread has been running on a core so far (0 where nobody counts them).
fn ran() -> f64 {
    #[cfg(target_os = "macos")]
    {
        extern "C" {
            fn clock_gettime_nsec_np(clock: u32) -> u64;
        }
        const CLOCK_THREAD_CPUTIME_ID: u32 = 16;
        return unsafe { clock_gettime_nsec_np(CLOCK_THREAD_CPUTIME_ID) } as f64 * 1e-9;
    }
    #[allow(unreachable_code)]
    0.0
}
/// What all games have done so far.
#[derive(Default)]
struct Sum {
    moves: AtomicU64,
    lines: AtomicU64,
    /// microseconds: searching, on a core during that, and waiting for the GPU
    took: AtomicU64,
    core: AtomicU64,
    idle: AtomicU64,
    /// with ALIKE: turns compared, others played, millionths of the lines that went elsewhere
    turns: AtomicU64,
    others: AtomicU64,
    apart: AtomicU64,
}
impl Sum {
    fn compare(&self, a: &[(RawTurn, u32)], b: &[(RawTurn, u32)]) {
        let best = |l: &[(RawTurn, u32)]| l.iter().max_by_key(|t| t.1).map(|t| t.0);
        let all = |l: &[(RawTurn, u32)]| l.iter().map(|t| t.1).sum::<u32>().max(1) as f64;
        let of = |l: &[(RawTurn, u32)], t: RawTurn| l.iter().find(|q| q.0 == t).map_or(0.0, |q| q.1 as f64) / all(l);
        // (turns that stand in one list only are shots ahead of a target)
        let off: f64 = a.iter().map(|q| (of(a, q.0) - of(b, q.0)).max(0.0)).sum();
        self.turns.fetch_add(1, Relaxed);
        self.others.fetch_add((best(a) != best(b)) as u64, Relaxed);
        self.apart.fetch_add((off * 1e6) as u64, Relaxed);
    }
}
impl By<'_> {
    /// The turns of both fighters with their lines after a search from `s`. Err: the GPU lost a batch.
    fn search(&mut self, e: &Engine, s: &State, cfg: &PvConfig, sum: &Sum) -> Result<[Vec<(RawTurn, u32)>; 2], Not> {
        let (t, on) = (Instant::now(), ran());
        let root = match self {
            By::Cpu(q, lines) => {
                q.iterate(s, *lines);
                q.root()
            }
            By::Gpu(f, lines, out, on) => {
                if *on { f.aim(s, cfg) } else { f.plant(0, s, cfg)? }
                *on = true;
                let was = f.idle;
                f.run(*lines, None, *out, Some(&Lead { e, cfg, root: s }))?;
                sum.idle.fetch_add(((f.idle - was) * 1e6) as u64, Relaxed);
                f.root()
            }
        };
        sum.took.fetch_add(t.elapsed().as_micros() as u64, Relaxed);
        sum.core.fetch_add(((ran() - on) * 1e6) as u64, Relaxed);
        sum.lines.fetch_add(match self { By::Cpu(_, n) | By::Gpu(_, n, ..) => *n as u64 }, Relaxed);
        Ok(root.map(|l| l.iter().map(|q| (q.0, q.1)).collect()))
    }
}

/// One game, played to its end. None: the time was over first.
fn game(e: &Engine, by: &mut [By; 2], id: u64, cfg: &PvConfig, sum: &Sum, alike: bool, over: &dyn Fn() -> bool) -> Result<Option<State>, Not> {
    let mut s = e.new_match(5000 + (id / 2) as i64);
    let mut rng = Rng::new(77 + id / 2);
    for q in by.iter_mut() {
        match q {
            By::Cpu(q, _) => q.clear(),
            By::Gpu(.., on) => *on = false,
        }
    }
    while s.result.is_none() {
        let mut pair = [RawTurn::IDLE; 2];
        if (0..2).any(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle) {
            for p in 0..if alike { 1 } else { 2 } {
                if over() {
                    return Ok(None);
                }
                // A has seat 0 in even games
                let seat = if id % 2 == 0 { p } else { 1 - p };
                let root = by[p].search(e, &s, cfg, sum)?;
                pair[seat] = pick(&root[seat], if s.tick < 12 { 1.0 } else { 0.0 }, &mut rng);
                if alike {
                    let other = by[1].search(e, &s, cfg, sum)?;
                    pair[1 - seat] = pick(&root[1 - seat], if s.tick < 12 { 1.0 } else { 0.0 }, &mut rng);
                    for x in (0..2).filter(|x| s.fighters[*x].alive && s.fighters[*x].state == FState::Idle) {
                        sum.compare(&root[x], &other[x]);
                    }
                }
            }
            sum.moves.fetch_add(1, Relaxed);
        }
        e.step(&mut s, &pair);
        for q in by.iter_mut() {
            match q {
                By::Cpu(q, _) => {
                    q.advance(&pair[0], &pair[1]);
                }
                By::Gpu(f, .., on) => *on = *on && f.advance(&pair, cfg),
            }
        }
    }
    Ok(Some(s))
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 9 {
        eprintln!("matchgpu MAP A.json B.json FIRST PAIRS THREADS A_SETTING B_SETTING OUT.jsonl   (a setting: 142000:2w2048f512)");
        std::process::exit(2)
    }
    let e = Engine::shipped(&a[0]);
    let nets = [1, 2].map(|k| PvNet::load(std::path::Path::new(&a[k])).expect("a network"));
    let num = |k: usize| a[k].parse::<u64>().expect("a number");
    let (first, pairs, threads) = (num(3), num(4), num(5) as usize);
    let live = a[0] != "arena-21" && !std::env::var("LIVE").is_ok_and(|v| v == "0");
    let cfg = PvConfig { corner: [live as u8 * 2; 2], lead_at: live as u32 * 256, ..PvConfig::default() };
    let ways = [6, 7].map(|k| way(&a[k], &cfg));
    let alike = std::env::var_os("ALIKE").is_some();
    let limit = std::env::var("STOP_AFTER").ok().map(|v| Duration::from_secs_f64(v.parse().expect("seconds")));
    let old = std::fs::read_to_string(&a[8]).unwrap_or_default();
    let had: std::collections::HashSet<u64> = old.lines().filter_map(|l| l.strip_prefix("{\"id\":")?.split(',').next()?.parse().ok()).collect();
    let todo: Vec<u64> = (2 * first..2 * (first + pairs)).filter(|k| !had.contains(k)).collect();
    let out = Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(&a[8]).expect("OUT"));
    println!("{} games to play, {} played already, live shots {live}", todo.len(), had.len());

    static NEVER: AtomicBool = AtomicBool::new(false);
    let t0 = Instant::now();
    let tables = Tables::new(&e, live).expect("rules and a map the GPU search covers");
    let side = std::env::var_os("GPUSEARCH_SIDE").is_some();
    let make = |p: usize| match ways[p].how {
        None => By::Cpu(Box::new(Search::new(&e, &nets[p], PvConfig { max_nodes: 6000.max(6 * ways[p].lines as usize), ..cfg })), ways[p].lines),
        Some((how, n)) => {
            let mut chip = open(vec![(&nets[p], tables.clone())], &how, 1024, side, &NEVER).unwrap_or_else(|why| {
                eprintln!("{why}");
                std::process::exit(1)
            });
            // (several searches share the GPU, and nobody waits for a move)
            chip.patient(5.0);
            let mut f = Flow::new(chip, &how);
            (f.few, f.least) = (ways[p].few, ways[p].least);
            By::Gpu(Box::new(f), ways[p].lines, n, false)
        }
    };
    let seats: Vec<[By; 2]> = (0..threads).map(|_| [make(0), make(1)]).collect();
    println!("ready after {:.1} s", t0.elapsed().as_secs_f64());

    let (next, t0, sum) = (AtomicUsize::new(0), Instant::now(), Sum::default());
    let over = || limit.is_some_and(|l| t0.elapsed() > l);
    std::thread::scope(|sc| {
        for mut by in seats {
            let (next, todo, sum, over, out, e, cfg) = (&next, &todo, &sum, &over, &out, &e, &cfg);
            sc.spawn(move || {
                while let Some(&id) = todo.get(next.fetch_add(1, Relaxed)) {
                    let t = Instant::now();
                    let end = loop {
                        match game(e, &mut by, id, cfg, sum, alike, over) {
                            Ok(end) => break end,
                            // the same game again, once the GPU is back
                            Err(why) => {
                                eprintln!("game {id}: {why:?}, from its start again");
                                let from = Instant::now();
                                while by.iter_mut().any(|q| if let By::Gpu(f, ..) = q { !f.recover() } else { false }) {
                                    assert!(from.elapsed() < Duration::from_secs(60), "the GPU does not come back");
                                    std::thread::sleep(Duration::from_millis(20));
                                }
                            }
                        }
                    };
                    let Some(s) = end else { break };
                    if alike {
                        continue;
                    }
                    let z = outcome(&s).unwrap_or(0.0) as i8;
                    let secs = t.elapsed().as_secs_f64();
                    writeln!(out.lock().unwrap(), "{{\"id\":{id},\"a\":{},\"ticks\":{},\"lines\":[{},{}],\"secs\":{secs:.1}}}", if id % 2 == 0 { z } else { -z }, s.tick, ways[0].lines, ways[1].lines).unwrap();
                }
            });
        }
    });
    let (took, get) = (t0.elapsed().as_secs_f64(), |v: &AtomicU64| v.load(Relaxed) as f64);
    println!("{:.0} s: {:.0} moves of both sides, {:.0} lines a second in all; a search takes {:.0} ms; of that it is on a core {:.0}% of the time (other programs have it the rest) and waits for the GPU {:.0}%", took, get(&sum.moves), get(&sum.lines) / took, get(&sum.took) / get(&sum.moves).max(1.0) / 2e3, 100.0 * get(&sum.core) / get(&sum.took).max(1.0), 100.0 * get(&sum.idle) / get(&sum.took).max(1.0));
    if alike {
        let n = get(&sum.turns).max(1.0);
        println!("{n:.0} turns: {:.2}% of B's lines went elsewhere, another turn played {:.2}% of the time", get(&sum.apart) / n / 1e4, 100.0 * get(&sum.others) / n);
    }
}
