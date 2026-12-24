//! Several searches side by side along one game, each with its own tree kept from tick to tick as in a match:
//!   along MAP NET.json FIRST_TICK TICKS WAY..
//! WAY as in `asif`, where `b0` is as many lines as the way before it did. A line a tick and fighter with both free: for every way its most tried turn, the lines
//! that had and what it is worth, the best worth of the turns with a hundredth of the lines, and all lines. `less` = how much better the best is: at the end the average of it
//! for each way, and how often it was .01 and more. A search that plays its most tried turn gives that away by its own count.
//! SHOW=1: also all turns with three in a thousand of a way's lines or more, each with its part of them and what it is worth.
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::state::{FState, State};
use victris_engine::{Engine, RawTurn};
use victris_gpusearch::flow::{self, Flow, FlowHow, Lead};
use victris_gpusearch::joint::{Joint, JointHow};
use victris_gpusearch::{tops::TopsHow, twin::Twin};
use victris_gpusearch::wave::{self, WaveHow, Waves};
use victris_gpusearch::Tables;

enum Side<'a> {
    Joint(Box<Joint<flow::Slow<'a>, wave::Slow<'a>>>),
    Today(Box<Flow<flow::Slow<'a>>>),
    Waves(Box<Waves<wave::Slow<'a>>>),
    Twin(Box<Twin<flow::Slow<'a>, wave::Slow<'a>>>),
}

/// The number after letter `c` in a way, or `or`.
fn set(way: &str, c: char, or: u32) -> u32 {
    way.split_once(c).map_or(or, |(_, v)| v.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().expect("a number in the way"))
}
/// What the halves of a `p` way tell each other: `T` times in a search (24; 0: nothing), the positions with `Y` of 10,000 lines (40).
fn tops(w: &str) -> Option<TopsHow> {
    let times = set(w, 'T', 24) as u32;
    (times > 0).then(|| TopsHow { times, part: set(w, 'Y', 40) as f32 * 1e-4, ..TopsHow::default() })
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (e, net) = (Engine::shipped(&a[0]), PvNet::load(std::path::Path::new(&a[1])).expect("the map's network").widened());
    let (first, many): (usize, usize) = (a[2].parse().expect("a tick"), a[3].parse().expect("how many"));
    let ways = &a[4..];
    let list = |name: &str, or: &str| std::env::var(name).unwrap_or(or.into()).split(',').map(|v| v.parse::<f64>().expect("a number")).collect::<Vec<_>>();
    let (toll, room) = (list("TOLL", "0.446,0.000115"), list("ROOM", "1500000,900000"));
    let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
    let tables = || vec![(&net, Tables::new(&e, true).unwrap())];
    let mut by: Vec<Side> = ways.iter().map(|w| {
        if w.starts_with('w') {
            let how = WaveHow { width: set(w, 'w', 16384), ..WaveHow::with_room(room[0] as u32) };
            return Side::Waves(Box::new(Waves::new(wave::Slow::new(tables(), &how), &how)));
        }
        let joint = w.starts_with('j');
        let one = FlowHow { most: 2048, together: if joint { 8 } else { 1 }, own: if joint { victris_gpusearch::joint::OWN } else { 0 }, ..FlowHow::with_room(room[1] as u32) };
        let mut f = Flow::new(flow::Slow::new(tables(), &one, 1024, 2), &one);
        f.weighing(set(w, 'W', 0));
        f.weighing_every(set(w, 'V', 256));
        if set(w, 'R', 0) != 0 { f.rounded_to_nearest(); }
        if !joint && !w.starts_with('p') { return Side::Today(Box::new(f)); }
        let how = WaveHow::with_room(room[0] as u32);
        if w.starts_with('p') { return Side::Twin(Box::new(Twin::new(f, Waves::new(wave::Slow::new(tables(), &how), &how), 2, tops(w)))); }
        Side::Joint(Box::new(Joint::new(f, Waves::new(wave::Slow::new(tables(), &how), &how), JointHow { direct: set(w, 'D', 1) != 0, weighs: set(w, 'M', 0) != 0, ..JointHow::default() })))
    }).collect();
    let game = victris_gpusearch::game::game(&e, &net, cfg, first + many);
    let show = std::env::var_os("SHOW").is_some();
    let said = |t: &RawTurn| -> String {
        use victris_engine::turn::{AttackIn, DirIn, TargetIn};
        let way = match (t.mv, t.dash) { (DirIn::Dir(d), _) => format!("step{d}"), (_, DirIn::Dir(d)) => format!("dash{d}"), _ => "idle".into() };
        match t.attack { AttackIn::Named { attack, target: TargetIn::Tile(p) } => format!("{way}+{attack}@{},{}", p[0], p[1]), AttackIn::None => way, ref x => format!("{way}+{x:?}") }
    };
    let mut before: Option<State> = None;
    let mut less = vec![(0f64, 0u32, 0u32); ways.len()];
    for (s, _) in &game[first..] {
        let free = |x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle;
        let lead = Lead { e: &e, cfg: &cfg, root: s, net: None };
        let (mut last, mut says) = (0, [vec![], vec![]]);
        for (k, side) in by.iter_mut().enumerate() {
            let w = &ways[k];
            let old = before.as_ref();
            let root = match side {
                Side::Joint(j) => {
                    if old.is_some_and(|o| j.advance_to(&e, o, s, &cfg)) { j.aim(s, &cfg) } else { j.plant_by(0, s, &cfg, None).unwrap() }
                    if !(free(0) || free(1)) { continue; }
                    j.waves.toll = Some([toll[0], toll[1], set(w, 'j', 150) as f64, 0.0]);
                    j.join(0, s, &cfg, None).unwrap();
                    let had = j.visits();
                    j.as_if(set(w, 'z', 20), [set(w, 'a', 1100) as f64, 2000.0], 2, Some(&lead)).unwrap();
                    j.waves.toll = None;
                    last = j.visits().saturating_sub(had);
                    j.root()
                }
                Side::Twin(t) => {
                    if !(old.is_some_and(|o| t.advance_to(&e, o, s, &cfg))) { t.plant_by(0, s, &cfg, None).unwrap() } else { t.aim(s, &cfg) }
                    if !(free(0) || free(1)) { continue; }
                    // (up to 2,000 it is a time, else so many lines)
                    let much = set(w, 'p', 150);
                    if much <= 2000 { t.waves.toll = Some([toll[0], toll[1], much as f64, 0.0]); }
                    last = t.run_each([if much <= 2000 { u32::MAX } else { much }, set(w, 'f', 100_000)], None, 1, &lead).unwrap();
                    t.waves.toll = None;
                    t.root()
                }
                Side::Today(f) => {
                    if old.is_some_and(|o| f.advance_to(&e, o, s, &cfg)) { f.aim(s, &cfg) } else { f.plant(0, s, &cfg).unwrap() }
                    if !(free(0) || free(1)) { continue; }
                    let lines = match set(w, 'b', 0) { 0 => last, v => v };
                    f.run(lines, None, 2, Some(&lead)).unwrap();
                    f.root()
                }
                Side::Waves(f) => {
                    if old.is_some_and(|o| f.advance_to(&e, o, s, &cfg)) { f.aim(s, &cfg) } else { f.plant(0, s, &cfg).unwrap() }
                    if !(free(0) || free(1)) { continue; }
                    let lines = match set(w, 'b', 0) { 0 => last, v => v };
                    f.run(lines, None, 2, Some(&lead)).unwrap();
                    f.root()
                }
            };
            for x in (0..2).filter(|&x| free(x) && root[x].len() > 1) {
                let all: u32 = root[x].iter().map(|t| t.1).sum();
                let most = root[x].iter().max_by_key(|t| t.1).unwrap();
                let best = root[x].iter().filter(|t| t.1 > 0 && t.1 as f64 >= 0.01 * all as f64).fold(most.2, |m, t| m.max(t.2));
                less[k] = (less[k].0 + (best - most.2) as f64, less[k].1 + (best - most.2 >= 0.01) as u32, less[k].2 + 1);
                says[x].push(format!("[{:?},{},{},{best},{all},{last}]", format!("{:?}", most.0), most.1, most.2));
                if show {
                    let mut l = root[x].clone();
                    l.sort_by_key(|t| std::cmp::Reverse(t.1));
                    println!("SHOW tick {} fighter {x} {w}: {}", s.tick, l.iter().take_while(|t| t.1 > 0 && t.1 as f64 >= 0.003 * all as f64).map(|t| format!("{} {:.3} {:+.4}", said(&t.0), t.1 as f64 / all as f64, t.2)).collect::<Vec<_>>().join(", "));
                }
            }
        }
        for x in 0..2 { if !says[x].is_empty() { println!("MOVE {{\"map\":{:?},\"tick\":{},\"x\":{x},\"ways\":[{}]}}", a[0], s.tick, says[x].join(",")); } }
        before = Some(*s);
    }
    for (w, l) in ways.iter().zip(&less) { println!("LESS {w} on {}: {:.5} a move, {} of {} by .01 and more", a[0], l.0 / l.2.max(1) as f64, l.1, l.2); }
}
