//! Why a search makes few lines at some turns of a real game: the same positions with other settings, and what the search did.
//!   slow NETS REPLAY.jsonl SEAT TICKS(494,495,..) MS WAY..      WAY: f512t8w2048 (positions a batch waits for, lines as one, lines waiting)
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use victris_engine::observe::can_see;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::replay::parse_replay;
use victris_engine::state::Since;
use victris_engine::State;
use victris_gpusearch::flow::{self, Chip, Flow, FlowHow, Lead};
use victris_gpusearch::Tables;
static NEVER: AtomicBool = AtomicBool::new(false);
fn set(w: &str, c: char, or: u32) -> u32 { w.split_once(c).map_or(or, |(_, v)| v.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().expect("a number")) }
fn main() {
    victris_gpusearch::rank::fast();
    let a: Vec<String> = std::env::args().skip(1).collect();
    let r = parse_replay(&std::fs::read_to_string(&a[1]).expect("the replay")).expect("a replay");
    let e = &r.engine;
    let me: usize = a[2].parse().expect("the seat, 0 or 1");
    let ticks: Vec<i32> = a[3].split(',').map(|t| t.parse().expect("a tick")).collect();
    let ms: u64 = a[4].parse().expect("ms");
    let map = std::env::var("SLOW_MAP").expect("SLOW_MAP");
    let net = PvNet::load(&std::path::Path::new(&a[0]).join(format!("{map}.json"))).expect("the map's network").widened();
    let mut states = Vec::new();
    let mut s = State { since: Since::new(me), ..e.new_match(r.seed) };
    for t in &r.ticks { states.push(s); e.step(&mut s, &t.turns); }
    println!("replay: {} ticks, the end as played: tick {} hp {} {}", r.ticks.len(), s.tick, s.fighters[0].hp, s.fighters[1].hp);
    let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
    for w in &a[5..] {
        let mut sides = [{
        let how = FlowHow { most: set(w, 'w', 2048), known: 1 << 20, ..FlowHow::with_room(1_000_000) };
        let chip: Box<dyn Chip + Send> = flow::open(vec![(&net, Tables::new(e, true).expect("a map of today's"))], &how, 1024, false, &NEVER).expect("the GPU");
        let mut f = Flow::new(chip, &how);
        f.ahead_of(0);
        f.fewest = set(w, 'f', 0);
        f.under_way(how.most);
        f.together(set(w, 't', 1), 128);
        f.chip.look_up(true);
        (w, f)
        }];
    for &t in &ticks {
        let s = &states[t as usize];
        assert_eq!(s.tick, t);
        if w == &a[5] { println!("TICK {t} hp {} {} {} {:?} {:?}", s.fighters[me].hp, s.fighters[1 - me].hp, if can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) { "in sight" } else { "hidden" }, s.fighters[me].state, s.fighters[1 - me].state); }
        for (w, f) in &mut sides {
            f.plant(0, s, &cfg).unwrap_or_else(|why| panic!("{why:?}"));
            let (was, batches, idle) = (f.told().0, f.batches, f.idle);
            let begun = Instant::now();
            f.run(u32::MAX, Some(begun + Duration::from_millis(ms)), 2, Some(&Lead { e, cfg: &cfg, root: s, net: None })).unwrap_or_else(|_| panic!("no answer"));
            let took = begun.elapsed().as_secs_f64() * 1e3;
            let now = f.told().0;
            let m = |a: u32, b: u32| a.wrapping_sub(b);
            let (lines, asked, b) = (m(now.lines, was.lines), m(now.asked, was.asked), f.batches as u32 - batches as u32);
            let l = lines.max(1) as f64;
            println!("{t:4} {w:14} {took:4.0} ms  lines {lines:8}  a ms {:6.0}  positions asked for {asked:7} ({:3.0}% of the lines)  known at once {:3.0}%  walks {:5.2} a line  stopped {:8} ({:4.0}%)  joined {:6}  batches {b:5} of {:4.0}  longest {:3}  value {:.3}  the core waited {:.0}%",
                l / took, 100.0 * asked as f64 / l, 100.0 * m(now.at_once, was.at_once) as f64 / l, m(now.walks, was.walks) as f64 / l, m(now.stopped, was.stopped), 100.0 * m(now.stopped, was.stopped) as f64 / l, m(now.joined, was.joined), asked as f64 / b.max(1) as f64, now.deep, f.value(), 100.0 * (f.idle - idle) * 1e3 / took);
        }
    }
    }
}
