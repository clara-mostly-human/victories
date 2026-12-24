//! How good the turns are that searches choose, each at its own speed on a real GPU, by two deep searches of the two kinds:
//!   grade NETS_FOLDER MAP FIRST_GAME POSITIONS MS WAY..
//! WAY as in `play`: `2k0t8h128w2048n512` the core's search, `jWIDTH..` both halves (`joint`), `wWIDTH` the waves alone; behind it `@450` its own
//! ms, or `@300000l` so many new lines however long they take, and with a `!` before that it has no tree from the tick before. The first one is what all
//! others are held against.
//! The positions are from games of the first way with itself, a few ms a move, one every GRADE_EVERY=100 ticks, sooner in one game than in the next.
//! Each way looks at the position a tick before first and goes on with that tree, as in a match.
//! GRADE_LONG=1500: ms of each deep search; GRADE_MOST=2: seconds that so many lines may take; GRADE_ROOM=waves,flow: positions there is room for (3000000,1200000).
//! What a turn gives up: the deep search's mean for its own choice less its mean for that turn. A turn that it thought little of gets 0.25 s of lines of
//! its own first, against the replies that it found best (`ponder`).
//! A line a position: POSITION number game tick, then for each way its new lines, those it kept from the tick before, its ms late, what its value is off by
//! from the two judges', and for each fighter that can act whether it chose as the judges did, what it gives up by each, and the part of its lines at
//! other turns than theirs. GRADE lines every 20 positions and at the end: the same on average, and what it gives up, the lines elsewhere and the
//! value's error less those of the first way on the same turns.
//! GRADE_LONG=0: no judges, only what each way did, 0.6 s a position for two ways of 150 ms: a line for each, NEW position game tick way, new lines, those it kept
//! and its ms late, and of both halves the core's own lines, how many stopped, its ms with nothing to do, waves, the lines they brought, how often they were
//! called and how often the halves told each other something. At the end how many positions had fewer lines than by the first way, and how many times as many
//! at these and at the others. An average hides such places.
//! LOST: the GPU gave no answer in time, and the position was thought over again with a new tree.
//! Without a GPU it runs on the processor, far slower.

use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, PvConfig, Rng};
use victris_engine::state::FState;
use victris_engine::{Engine, RawTurn, State};
use victris_gpusearch::flow::{self, Chip, Flow, FlowHow, Lead};
use victris_gpusearch::joint::{Joint, JointHow};
use victris_gpusearch::wave::{self, Sea, WaveHow, Waves};
use victris_gpusearch::Tables;

type AnyChip = Box<dyn Chip + Send>;
type AnySea = Box<dyn Sea + Send>;
/// A search's memory; ways that differ only in how the halves share the work have the same.
enum Side {
    Flow(Box<Flow<AnyChip>>),
    Joint(Box<Joint<AnyChip, AnySea>>),
}
struct Way {
    name: String,
    side: usize,
    /// batches or waves out
    out: usize,
    how: JointHow,
    /// only the waves of a `Side::Joint`
    alone: bool,
    think: Duration,
    most: u32,
    /// starts with no tree
    anew: bool,
}
type Turns = [Vec<(RawTurn, u32, f32)>; 2];

/// The number behind a letter of a way.
fn set(w: &str, c: char, or: u32) -> u32 {
    w.split_once(c).map_or(or, |(_, v)| v.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().expect("a number in a way"))
}
/// The part of the lines of `a` at other turns than those of `b`.
fn elsewhere(a: &[(RawTurn, u32, f32)], b: &[(RawTurn, u32, f32)]) -> f64 {
    let [n, m] = [a, b].map(|l| l.iter().map(|t| t.1 as f64).sum::<f64>().max(1.0));
    1.0 - a.iter().map(|t| (t.1 as f64 / n).min(b.iter().filter(|u| u.0 == t.0).map(|u| u.1 as f64).sum::<f64>() / m)).sum::<f64>()
}
fn can_act(s: &State, x: usize) -> bool { s.fighters[x].alive && s.fighters[x].state == FState::Idle }

struct Kit<'a> {
    e: &'a Engine,
    cfg: PvConfig,
    sides: Vec<(String, Side)>,
}
impl Kit<'_> {
    /// Its tree goes on from `old` if it can. Returns the new lines.
    fn ask(&mut self, w: &Way, old: Option<&State>, s: &State) -> (u32, f64) {
        for again in 0..5 {
            let begun = Instant::now();
            match self.once(w, if again == 0 { old } else { None }, s, begun) {
                Ok(lines) => return (lines, if w.most < u32::MAX { 0.0 } else { (begun.elapsed().as_secs_f64() - w.think.as_secs_f64()) * 1e3 }),
                Err(why) => println!("LOST tick {}: {}, {why} after {:.0} ms", s.tick, w.name, begun.elapsed().as_secs_f64() * 1e3),
            }
            let from = Instant::now();
            while !match &mut self.sides[w.side].1 { Side::Flow(f) => f.recover(), Side::Joint(j) => j.recover() } {
                assert!(from.elapsed().as_secs() < 30, "the GPU has not ended what it was given for 30 s");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        panic!("the GPU gave no answer five times in a row")
    }
    fn once(&mut self, w: &Way, old: Option<&State>, s: &State, begun: Instant) -> Result<u32, String> {
        let (e, cfg, until) = (self.e, &self.cfg, Some(begun + w.think));
        let lost = |_| "the GPU gave no answer".to_string();
        let lead = Lead { e, cfg, root: s };
        match &mut self.sides[w.side].1 {
            Side::Flow(f) => {
                if old.is_some_and(|o| f.advance_to(e, o, s, cfg)) { f.aim(s, cfg) } else { f.plant(0, s, cfg).map_err(|why| format!("{why:?}"))? }
                f.run(w.most, until, w.out, Some(&lead)).map_err(lost)
            }
            Side::Joint(j) if w.alone => {
                let q = &mut j.waves;
                if old.is_some_and(|o| q.advance_to(e, o, s, cfg)) { q.aim(s, cfg) } else { q.plant(0, s, cfg).map_err(|why| format!("{why:?}"))? }
                q.run(w.most, until, w.out, Some(&lead)).map_err(lost)
            }
            Side::Joint(j) => {
                j.how = w.how;
                if old.is_some_and(|o| j.advance_to(e, o, s, cfg)) { j.aim(s, cfg) } else { j.plant_by(0, s, cfg, None).map_err(|why| format!("{why:?}"))? }
                j.run(w.most, until, w.out, &lead).map_err(lost)
            }
        }
    }
    fn root(&mut self, w: &Way) -> Turns {
        match &mut self.sides[w.side].1 { Side::Flow(f) => f.root(), Side::Joint(j) if w.alone => j.waves.root(), Side::Joint(j) => j.root() }
    }
    fn value(&mut self, w: &Way) -> f64 {
        (match &mut self.sides[w.side].1 { Side::Flow(f) => f.value(), Side::Joint(j) if w.alone => j.waves.value(), Side::Joint(j) => j.value() }) as f64
    }
    /// More lines for turn `t` of fighter `x`, against what the other one does so far.
    /// (M1 Max: where the GPU gives no answer the position is thought over again, as in `ask`.)
    fn more(&mut self, w: &Way, x: usize, t: &RawTurn, s: &State) {
        for _ in 0..5 {
            let until = Some(Instant::now() + Duration::from_millis(250));
            let went = match &mut self.sides[w.side].1 {
                Side::Flow(f) => f.ponder(x, t, u32::MAX, until, w.out),
                Side::Joint(j) if w.alone => j.waves.ponder(x, t, u32::MAX, until, w.out),
                Side::Joint(j) => j.ponder(x, t, u32::MAX, until, w.out),
            };
            if went.is_ok() { return; }
            println!("LOST tick {}: {}, while it looked closer at a turn", s.tick, w.name);
            let from = Instant::now();
            while !match &mut self.sides[w.side].1 { Side::Flow(f) => f.recover(), Side::Joint(j) => j.recover() } {
                assert!(from.elapsed().as_secs() < 30, "the GPU has not ended what it was given for 30 s");
                std::thread::sleep(Duration::from_millis(5));
            }
            self.ask(w, None, s);
        }
        panic!("the GPU gave no answer five times in a row")
    }
    /// Waves that went since the tree was new.
    fn waves(&mut self, w: &Way) -> u32 {
        match &mut self.sides[w.side].1 { Side::Joint(j) => j.waves.told().waves, _ => 0 }
    }
    fn stay_ready(&mut self) {
        for (_, s) in &mut self.sides {
            match s { Side::Flow(f) => f.chip.stay_ready(), Side::Joint(j) => { j.waves.sea.stay_ready(); j.flow.chip.stay_ready() } }
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| a[i].parse::<usize>().expect("a number");
    let (map, first, positions, think) = (&a[1], n(2), n(3), n(4) as u64);
    let e = Engine::shipped(map);
    let net: &'static PvNet = Box::leak(Box::new(PvNet::load(std::path::Path::new(&format!("{}/{map}.json", a[0]))).expect("the map's network").widened()));
    let long: u64 = std::env::var("GRADE_LONG").map_or(1500, |v| v.parse().expect("ms"));
    let rooms: Vec<u32> = std::env::var("GRADE_ROOM").unwrap_or("3000000,1200000".into()).split(',').map(|v| v.parse().expect("a number")).collect();
    let still: u64 = std::env::var("GRADE_MOST").map_or(2, |v| v.parse().expect("seconds"));
    static NEVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let parts = || vec![(net, Tables::new(&e, true).unwrap())];
    let chip = |how: &FlowHow, size: usize| -> AnyChip { flow::open(parts(), how, size, false, &NEVER).unwrap_or_else(|_| Box::new(flow::Slow::new(parts(), how, 128, 2))) };
    let mut kit = Kit { e: &e, cfg: PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() }, sides: Vec::new() };
    let mut way = |name: &str, ms: u64| -> Way {
        let (anew, plain) = (name.contains('!'), name.replace('!', ""));
        let (w, limit) = plain.split_once('@').unwrap_or((&plain, ""));
        let most = limit.strip_suffix('l').map_or(u32::MAX, |v| v.parse().expect("lines"));
        let think = if most < u32::MAX { Duration::from_secs(still) } else if limit.is_empty() { Duration::from_millis(ms) } else { Duration::from_millis(limit.parse().expect("ms")) };
        let (kind, d) = (w.chars().next().unwrap(), JointHow::default());
        let how = JointHow { slices: set(w, 'z', d.slices), grain: set(w, 'r', (d.grain * 100.0) as u32) as f64 / 100.0, core: set(w, 'q', (d.core * 100.0) as u32) as f64 / 100.0, step: set(w, 'x', (d.step * 100.0).round() as u32) as f64 / 100.0, pays: match set(w, 'u', (d.pays * 100.0) as u32) { 9999 => f64::INFINITY, v => v as f64 / 100.0 }, ends: set(w, 'l', (d.ends / 1e5) as u32) as f64 * 1e5, keeps: set(w, 'y', 1) != 0, patient: set(w, 'N', d.patient), guess: set(w, 'G', d.guess), ..d };
        let (alone, both) = (kind == 'w', kind == 'w' || kind == 'j');
        let room = WaveHow::with_room(rooms[0]);
        let part = |c: char, of: f32, or: f32| if both { set(w, c, (or * of).round() as u32) as f32 / of } else { or };
        let wide = WaveHow { width: if both { set(w, kind, 16384) } else { 0 }, fill: set(w, 'f', 2), share: part('s', 100.0, room.share), cap: part('c', 10.0, room.cap), grow: part('g', 10.0, room.grow), bold: part('v', 10.0, room.bold), keen: part('K', 10.0, room.keen), ..room };
        let (known, together) = (set(w, 'n', 512), set(w, 't', if alone { 8 } else { 1 }));
        let waiting = if kind == 'j' { set(w, 'w', 2048) } else { 2048 };
        let key = if both { format!("{wide:?} {known} {together} {waiting}") } else { w.to_string() };
        let side = kit.sides.iter().position(|s| s.0 == key).unwrap_or_else(|| {
            let side = if both {
                let one = FlowHow { most: waiting, together, known: known * 1024, own: victris_gpusearch::joint::OWN, ..FlowHow::with_room(rooms[1]) };
                let mut f = Flow::new(chip(&one, waiting.clamp(2048, 4096) as usize / 2), &one);
                f.chip.look_up(known > 0);
                let sea: AnySea = wave::open(parts(), &wide, 0, "".as_ref()).unwrap_or_else(|_| Box::new(wave::Slow::new(parts(), &wide)));
                Side::Joint(Box::new(Joint::new(f, Waves::new(sea, &wide), how)))
            } else {
                let one = FlowHow { most: set(w, 'w', 1024), known: set(w, 'n', 0) * 1024, ..FlowHow::with_room(rooms[1]) };
                let mut f = Flow::new(chip(&one, if one.most > 2048 { 2048 } else { 1024 }), &one);
                f.ahead_of(set(w, 'k', 1));
                f.under_way(one.most);
                f.together(set(w, 't', 1), set(w, 'h', 128));
                f.chip.look_up(one.known > 0);
                Side::Flow(Box::new(f))
            };
            kit.sides.push((key, side));
            kit.sides.len() - 1
        });
        Way { name: name.into(), side, out: if both { set(w, 'o', 2) as usize } else { w.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().expect("batches out") }, how, alone, think, most, anew }
    };
    let ways: Vec<Way> = a[5..].iter().map(|w| way(w, think)).collect();
    let judges = [way(ways[0].name.split(['@', '!']).next().unwrap(), long), way(a[5..].iter().find(|w| w.starts_with('j')).map_or("j16384t8", |w| w.split(['@', '!']).next().unwrap()), long)];
    let quick = Way { think: Duration::from_millis(5), most: u32::MAX, ..way(ways[0].name.split(['@', '!']).next().unwrap(), 20) };
    #[cfg(target_os = "macos")]
    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0); }

    let every: usize = std::env::var("GRADE_EVERY").map_or(100, |v| v.parse().expect("ticks"));
    let mut places: Vec<(usize, State, State)> = Vec::new();
    for g in first.. {
        if places.len() >= positions { break; }
        let (mut s, mut rng, mut old) = (e.new_match(9000 + g as i64), Rng::new(177 + g as u64), None);
        while s.result.is_none() && places.len() < positions {
            let mut pair = [RawTurn::IDLE; 2];
            let some = can_act(&s, 0) || can_act(&s, 1);
            if some {
                if let (Some(o), true) = (old, (s.tick as usize + 20 * g) % every == 0) { places.push((g, o, s)); }
                kit.ask(&quick, old.as_ref(), &s);
                let root = kit.root(&quick);
                for x in 0..2 { pair[x] = pick(&root[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), if s.tick < 12 { 1.0 } else { 0.0 }, &mut rng); }
            }
            old = some.then_some(s);
            e.step(&mut s, &pair);
        }
    }
    println!("{} positions of {map} from {} games; judges {} and {}, {long} ms each", places.len(), places.last().unwrap().0 + 1 - first, judges[0].name, judges[1].name);

    // each way's new lines, those it kept, and the error of its value; for each turn: the position, whether it is the judges' choice, what it gives up by
    // each, and the part of its lines elsewhere
    let mut sums = vec![[Vec::new(), Vec::new(), Vec::new()]; ways.len()];
    let mut all: Vec<Vec<(usize, f64, [f64; 2], f64)>> = vec![Vec::new(); ways.len()];
    for (k, (g, old, s)) in places.iter().enumerate() {
        kit.stay_ready();
        let mut chose = Vec::new();
        for (i, w) in ways.iter().enumerate() {
            if !w.anew { kit.ask(w, None, old); }
            let had = kit.waves(w);
            let (l, late) = kit.ask(w, (!w.anew).then_some(old), s);
            let root = kit.root(w);
            let kept = root[0].iter().map(|t| t.1).sum::<u32>().saturating_sub(l);
            sums[i][0].push(l as f64);
            sums[i][1].push(kept as f64);
            if long == 0 {
                let more = match &mut kit.sides[w.side].1 {
                    Side::Joint(j) if !w.alone => {
                        let (d, t) = (j.did, j.waves.told());
                        // (with a new tree they are counted from nothing)
                        let had = if t.waves < had { 0 } else { had };
                        format!(" | {} {} {:.0} {} {} {} {}", d.core, d.stops, d.idle * 1e3, t.waves - had, l.saturating_sub(d.core), d.called, d.times)
                    }
                    _ => String::new(),
                };
                println!("NEW {k} {g} {} {} | {l} {kept} {late:.1}{more}", s.tick, w.name);
            }
            chose.push((l, kept, late, kit.value(w), root));
        }
        if long == 0 { continue; }
        let mut gave = vec![[[0f64; 2]; 2]; ways.len()];
        let mut same = vec![[0f64; 2]; ways.len()];
        let mut away = vec![[0f64; 2]; ways.len()];
        let mut off = vec![0f64; ways.len()];
        for (j, w) in judges.iter().enumerate() {
            kit.ask(w, None, s);
            let (root, v) = (kit.root(w), kit.value(w));
            for i in 0..ways.len() { off[i] += (chose[i].3 - v).abs() / 2.0; }
            for x in (0..2).filter(|x| can_act(s, *x)) {
                let (best, sum) = (*root[x].iter().max_by_key(|t| t.1).unwrap(), root[x].iter().map(|t| t.1 as f64).sum::<f64>());
                let mut known: Vec<(RawTurn, f64)> = vec![(best.0, best.2 as f64)];
                for i in 0..ways.len() {
                    let t = chose[i].4[x].iter().max_by_key(|t| t.1).map_or(RawTurn::IDLE, |t| t.0);
                    if !known.iter().any(|u| u.0 == t) {
                        if root[x].iter().find(|u| u.0 == t).is_none_or(|u| (u.1 as f64) < 0.1 * sum) { kit.more(w, x, &t, s); }
                        let now = kit.root(w)[x].iter().find(|u| u.0 == t).map_or(-1.0, |u| u.2 as f64);
                        known.push((t, now));
                    }
                    gave[i][x][j] = best.2 as f64 - known.iter().find(|u| u.0 == t).unwrap().1;
                    same[i][x] += (t == best.0) as u32 as f64 / 2.0;
                    away[i][x] += elsewhere(&chose[i].4[x], &root[x]) / 2.0;
                }
            }
        }
        let mut line = format!("POSITION {k} {g} {}", s.tick);
        for i in 0..ways.len() {
            sums[i][2].push(off[i]);
            line += &format!(" | {} {} {:.1} {:.4}", chose[i].0, chose[i].1, chose[i].2, off[i]);
            for x in (0..2).filter(|x| can_act(s, *x)) {
                line += &format!(" {:.1} {:.4} {:.4} {:.3}", same[i][x], gave[i][x][0], gave[i][x][1], away[i][x]);
                all[i].push((k, same[i][x], gave[i][x], away[i][x]));
            }
        }
        println!("{line}");
        if k % 20 == 19 || k + 1 == places.len() {
            // (a position's turns are not two different ones: what counts is their sum)
            let mean = |f: &dyn Fn(usize) -> f64| {
                let (c, mut by) = (all[0].len(), vec![0f64; k + 1]);
                for t in 0..c { by[all[0][t].0] += f(t); }
                let m = by.iter().sum::<f64>() / c as f64;
                let each = c as f64 / by.len() as f64;
                (m, 1.96 * (by.iter().map(|b| (b - m * each).powi(2)).sum::<f64>()).sqrt() / c as f64)
            };
            let of = |v: &[f64]| { let (n, m) = (v.len() as f64, v.iter().sum::<f64>() / v.len() as f64); (m, 1.96 * (v.iter().map(|x| (x - m).powi(2)).sum::<f64>()).sqrt() / n) };
            for (i, w) in ways.iter().enumerate() {
                let both = |i: usize, t: usize| (all[i][t].2[0] + all[i][t].2[1]) / 2.0;
                let (s, g, d) = (mean(&|t| all[i][t].1), mean(&|t| both(i, t)), mean(&|t| both(i, t) - both(0, t)));
                let one = [0, 1].map(|j| mean(&|t| all[i][t].2[j] - all[0][t].2[j]).0);
                let (e, f) = (mean(&|t| all[i][t].3), mean(&|t| all[i][t].3 - all[0][t].3));
                let (v, u) = (of(&sums[i][2]), of(&sums[i][2].iter().zip(&sums[0][2]).map(|(a, b)| a - b).collect::<Vec<_>>()));
                println!("GRADE {map} {} {}: {:.0} new lines on {:.0}; same choice {:.1}%; gives up {:.5}, {:+.5} +-{:.5} (by the core's kind {:+.5}, by both halves {:+.5}); lines elsewhere {:.4}, {:+.4} +-{:.4}; value off by {:.4}, {:+.4} +-{:.4}",
                    k + 1, w.name, of(&sums[i][0]).0, of(&sums[i][1]).0, 100.0 * s.0, g.0, d.0, d.1, one[0], one[1], e.0, f.0, f.1, v.0, u.0, u.1);
            }
        }
    }
    if long > 0 { return; }
    let mean = |v: &[f64]| (0.0 + v.iter().sum::<f64>()) / v.len().max(1) as f64;
    for (i, w) in ways.iter().enumerate() {
        // (where the first way has next to nothing to search, as when neither can act, it says nothing)
        let times: Vec<f64> = sums[i][0].iter().zip(&sums[0][0]).filter(|(_, b)| **b >= 5e3).map(|(a, b)| a / b).collect();
        let (fewer, more): (Vec<f64>, Vec<f64>) = times.iter().partition(|t| **t < 1.0);
        println!("LINES {map} {} {}: {:.0} new lines on {:.0}; fewer than {} at {} positions, {:.2} times as many there, {:.2} times at the other {}",
            times.len(), w.name, mean(&sums[i][0]), mean(&sums[i][1]), ways[0].name, fewer.len(), mean(&fewer), mean(&more), more.len());
    }
}
