//! (with the loop of lines.h) The tree kept from turn to turn, as in a game: what it says of each turn, to be set beside the same turn from an empty tree (`turns`).
//!   chain NETS LIST OUT MS THINK      (LIST as for `turns`, ticks in a row; THINK: ms more on the kept tree before the next tick, as the wait for it, 0 none)
use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use victris_engine::mixturn;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::replay::{parse_replay, Replay};
use victris_engine::state::Since;
use victris_engine::State;
use victris_gpusearch::flow::{self, Chip, FlowHow, GAsk, GGot, Kid, Lead, Lost, SLOTS};
use victris_gpusearch::lines::{Lines, Rules};
use victris_gpusearch::tree::{GAct, GNode};
use victris_gpusearch::{GAims, GPos, Tables};
/// The GPU, and how many positions a batch waits for while another is out
struct Fewest(Box<dyn Chip + Send>, usize);
impl Chip for Fewest {
    fn good(&self) -> usize { self.1 }
    fn turn_to(&mut self, map: usize) { self.0.turn_to(map) }
    fn tree(&mut self) -> (&mut [GNode], &mut [GPos], &mut [GAct], &mut [Kid]) { self.0.tree() }
    fn tables(&mut self) -> &mut Tables { self.0.tables() }
    fn aims(&mut self) -> &mut GAims { self.0.aims() }
    fn batch(&self) -> usize { self.0.batch() }
    fn clear(&mut self) { self.0.clear() }
    fn lists_from(&mut self, at: [u32; SLOTS]) { self.0.lists_from(at) }
    fn asks(&mut self, slot: usize) -> &mut [GAsk] { self.0.asks(slot) }
    fn start(&mut self, slot: usize, n: usize) { self.0.start(slot, n) }
    fn done(&mut self, slot: usize, wait: f64) -> Result<bool, Lost> { self.0.done(slot, wait) }
    fn answers(&self, slot: usize) -> (&[GAsk], &[GGot]) { self.0.answers(slot) }
    fn back(&mut self) -> bool { self.0.back() }
    fn look_up(&mut self, on: bool) { self.0.look_up(on) }
}
static NEVER: AtomicBool = AtomicBool::new(false);
fn ended(s: &State) -> Option<f32> { s.result.map(|r| match r.winner { Some(1) => 1.0, Some(2) => -1.0, _ => 0.0 }) }
fn main() {
    victris_gpusearch::rank::fast();
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (ms, think): (u64, u64) = (a[3].parse().expect("ms"), a[4].parse().expect("floor"));
    let have = std::fs::read_to_string(&a[2]).unwrap_or_default();
    let list: Vec<Vec<String>> = std::fs::read_to_string(&a[1]).expect("the list").lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).map(|l| l.split_whitespace().map(String::from).collect()).collect();
    let name = |f: &str| f.rsplit('/').next().unwrap().trim_end_matches(".jsonl").to_string();
    let list: Vec<&Vec<String>> = list.iter().filter(|l| !have.contains(&format!("\"game\":\"{}\",\"tick\":{},", name(&l[1]), l[3]))).collect();
    let mut games: HashMap<String, Replay> = HashMap::new();
    let mut maps: Vec<(String, String)> = Vec::new();
    for l in &list {
        if !games.contains_key(&l[1]) { games.insert(l[1].clone(), parse_replay(&std::fs::read_to_string(&l[1]).expect("the replay")).expect("a replay")); }
        if !maps.iter().any(|m| m.0 == l[0]) { maps.push((l[0].clone(), l[1].clone())); }
    }
    if maps.is_empty() { return; }
    let nets: Vec<PvNet> = maps.iter().map(|m| PvNet::load(&std::path::Path::new(&a[0]).join(format!("{}.json", m.0))).expect("the map's network").widened()).collect();
    let how = FlowHow { most: 2048, known: 1 << 20, ..FlowHow::with_room(2_000_000) };
    let chip: Box<dyn Chip + Send> = flow::open(maps.iter().zip(&nets).map(|(m, n)| (n, Tables::new(&games[&m.1].engine, true).expect("a map of today's"))).collect(), &how, 1024, false, &NEVER).expect("the GPU");
    let mut f = Lines::new(Fewest(chip, 512), &Rules::new(&PvConfig::default(), how.most, how.max_nodes, how.max_acts));
    f.chip.look_up(true);
    let mut out = std::fs::OpenOptions::new().create(true).append(true).open(&a[2]).expect("the output");
    let mut before: Option<(String, usize, State, PvConfig)> = None;
    for l in &list {
        let (r, me, t): (&Replay, usize, usize) = (&games[&l[1]], l[2].parse().expect("seat"), l[3].parse().expect("tick"));
        let e = &r.engine;
        let mut s = State { since: Since::new(me), ..e.new_match(r.seed) };
        for x in &r.ticks[..t] { e.step(&mut s, &x.turns); }
        // (foot-soldier's lists: the open map has no corner shots and no dodge rule)
        let open_map = l[0] == "arena-21";
        let cfg = PvConfig { lead_at: 256, corner: [if open_map { 0 } else { 3 }; 2], reach: true, whole: true, dodge: !open_map, lanes: true, ..PvConfig::default() };
        let (root, map) = (&s, maps.iter().position(|m| m.0 == l[0]).unwrap());
        let went = match &before {
            Some((g, k, old, oldcfg)) if *g == l[1] && k + 1 == t => {
                if think > 0 { f.run(u32::MAX, Some(Instant::now() + Duration::from_millis(think)), 2, Some(&Lead { e, cfg: oldcfg, root: old, net: None })).unwrap_or_else(|_| panic!("no answer")); }
                f.advance_to(e, old, root, &cfg)
            }
            _ => false,
        };
        if went { f.aim(root, &cfg); } else { f.plant(map, root, &cfg).unwrap_or_else(|w| panic!("{w:?}")); }
        let kept = if went { f.visits() } else { 0 };
        let held = f.value();
        f.run(u32::MAX, Some(Instant::now() + Duration::from_millis(ms)), 2, Some(&Lead { e, cfg: &cfg, root, net: None })).unwrap_or_else(|_| panic!("no answer"));
        let own = if me == 0 { 1.0 } else { -1.0 };
        let lists = f.root();
        let best = lists[me].iter().max_by_key(|a| a.1).unwrap().0;
        out.write_all(format!("{{\"game\":\"{}\",\"tick\":{t},\"kept\":{kept},\"held\":{:.4},\"said\":{:.4},\"new\":{},\"first\":\"{best:?}\"}}\n", name(&l[1]), own * held, own * f.value(), f.visits() - kept).as_bytes()).unwrap();
        before = Some((l[1].clone(), t, s, cfg.clone()));
    }
}
