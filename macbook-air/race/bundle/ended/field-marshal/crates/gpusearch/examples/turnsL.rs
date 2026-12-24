//! (with the loop of lines.h) What the search says of real positions, beside the table of each root's turns, solved: do our turns meet the other fighter's as often as both are played?
//!   turns NETS LIST OUT MS FLOOR      LIST: a line a position "map replay.jsonl seat tick" (the state before that tick's turns, by the engine from the seed)
//! OUT gets a JSON line a position; positions that are there already are left out. TURNS_TABLE=1: the lists and the table too, on the screen.
//! The settings are foot-soldier's (corner shots, frost reach, whole lists, dodge rule): one tree, batches of 512 at least, groups of 8 from 128 lines a turn on, 2,048 lines under way, known positions kept.
//! solved: the 14 most searched turns of each side all our own pushes and the turns really played, at least FLOOR lines a pair, pairs that end the game by the engine, solved by regrets.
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
    let (ms, floor): (u64, u32) = (a[3].parse().expect("ms"), a[4].parse().expect("floor"));
    let show = std::env::var("TURNS_TABLE").is_ok();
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
    for l in &list {
        let (r, me, t): (&Replay, usize, usize) = (&games[&l[1]], l[2].parse().expect("seat"), l[3].parse().expect("tick"));
        let e = &r.engine;
        let mut s = State { since: Since::new(me), ..e.new_match(r.seed) };
        for x in &r.ticks[..t] { e.step(&mut s, &x.turns); }
        // (foot-soldier's lists: the open map has no corner shots and no dodge rule)
        let open_map = l[0] == "arena-21";
        let cfg = PvConfig { lead_at: 256, corner: [if open_map { 0 } else { 3 }; 2], reach: true, whole: true, dodge: !open_map, lanes: true, ..PvConfig::default() };
        let (root, map) = (&s, maps.iter().position(|m| m.0 == l[0]).unwrap());
        f.plant(map, root, &cfg).unwrap_or_else(|w| panic!("{w:?}"));
        f.run(u32::MAX, Some(Instant::now() + Duration::from_millis(ms)), 2, Some(&Lead { e, cfg: &cfg, root, net: None })).unwrap_or_else(|_| panic!("no answer"));
        let (lists, value, lines) = (f.root(), f.value(), f.visits());
        let order: [Vec<usize>; 2] = [0, 1].map(|x| { let mut o: Vec<usize> = (0..lists[x].len()).filter(|i| lists[x][*i].1 > 0).collect(); o.sort_by_key(|i| std::cmp::Reverse(lists[x][*i].1)); o });
        let mut tops = [0, 1].map(|x| order[x][..order[x].len().min(14)].to_vec());
        for i in 0..lists[me].len() {
            if format!("{:?}", lists[me][i].0.attack).contains("attack: 2") && !tops[me].contains(&i) { tops[me].push(i); }
        }
        // and the turns both really played
        let mut played = [String::new(), String::new()];
        for x in 0..2 {
            let p = &r.ticks[t].turns[x];
            match lists[x].iter().position(|l| l.0.mv == p.mv && l.0.dash == p.dash && l.0.attack == p.attack) {
                Some(i) => { played[x] = format!("\"{:?}\",{:.5}", lists[x][i].0, lists[x][i].1 as f64 / lines as f64); if !tops[x].contains(&i) { tops[x].push(i); } }
                None => played[x] = format!("\"{p:?}\",null"),
            }
        }
        let at = |x: usize| { let p = &r.ticks[t].turns[x]; lists[x].iter().position(|l| l.0.mv == p.mv && l.0.dash == p.dash && l.0.attack == p.attack) };
        let over = |i: usize, j: usize| { let mut s = *root; e.step(&mut s, &[lists[0][i].0, lists[1][j].0]); ended(&s) };
        let all: Vec<(usize, usize)> = tops[0].iter().flat_map(|i| tops[1].iter().map(move |j| (*i, *j))).collect();
        let open: Vec<(usize, usize)> = all.iter().copied().filter(|p| over(p.0, p.1).is_none()).collect();
        f.fill_pairs(&open, floor, floor * 220, None, 2).unwrap_or(0);
        let (rows, cols) = (tops[0].len(), tops[1].len());
        let mut few = 0;
        let m: Vec<f32> = all.iter().map(|&(i, j)| over(i, j).unwrap_or_else(|| { let c = f.pair(i, j); few += (c.1 < floor / 4) as u32; c.0 })).collect();
        let back: Vec<f32> = (0..cols).flat_map(|c| (0..rows).map(move |r| (r, c))).map(|(r, c)| -m[r * cols + c]).collect();
        let (x, y) = (mixturn::solve(&m, rows, cols), mixturn::solve(&back, cols, rows));
        let worth: f32 = (0..rows).map(|r| (0..cols).map(|c| x[r] * y[c] * m[r * cols + c]).sum::<f32>()).sum();
        let sum: [f32; 2] = [0, 1].map(|x| tops[x].iter().map(|i| lists[x][*i].1 as f32).sum());
        let free: f32 = (0..rows).map(|r| (0..cols).map(|c| lists[0][tops[0][r]].1 as f32 / sum[0] * lists[1][tops[1][c]].1 as f32 / sum[1] * m[r * cols + c]).sum::<f32>()).sum();
        // what our most searched turn is sure of, by the table
        let sure = if me == 0 { (0..cols).map(|c| m[c]).fold(f32::MAX, f32::min) } else { (0..rows).map(|r| -m[r * cols]).fold(f32::MAX, f32::min) };
        let own = if me == 0 { 1.0 } else { -1.0 };
        // (what the two turns really played are worth together, for us, by the same table)
        let met = match (at(0), at(1)) { (Some(i), Some(j)) => format!("{:.4}", own * over(i, j).unwrap_or_else(|| f.pair(i, j).0)), _ => "null".to_string() };
        let line = format!("{{\"map\":\"{}\",\"game\":\"{}\",\"tick\":{t},\"seat\":{me},\"hp\":[{},{}],\"said\":{:.4},\"free\":{:.4},\"solved\":{:.4},\"first_sure\":{sure:.4},\"lines\":{lines},\"turns\":[{},{}],\"table\":[{rows},{cols}],\"open\":{},\"few\":{few},\"first\":\"{:?}\",\"played\":[{}],\"answered\":[{}],\"met\":{met}}}",
            l[0], name(&l[1]), s.fighters[me].hp, s.fighters[1 - me].hp, own * value, own * free, own * worth, order[me].len(), order[1 - me].len(), open.len(), lists[me][order[me][0]].0, played[me], played[1 - me]);
        out.write_all((line + "\n").as_bytes()).unwrap();
        if show {
            println!("{} tick {t} hp {}/{}: said {value:+.3} ({lines} lines), solved {worth:+.3} (both for fighter 0)", name(&l[1]), s.fighters[0].hp, s.fighters[1].hp);
            for (x, mix) in [(0, &x), (1, &y)] {
                println!("  fighter {x}: share of lines, value said; share when solved");
                for (k, i) in tops[x].iter().enumerate() { let l = &lists[x][*i]; println!("    {k:2} {:5.1}% {:+.3} | {:5.1}%  {:?}", 100.0 * l.1 as f32 / lines as f32, l.2, 100.0 * mix[k], l.0); }
            }
            println!("  the table, for fighter 0:");
            for r in 0..rows { println!("    {r:2} {}", (0..cols).map(|c| format!("{:+.2}", m[r * cols + c])).collect::<Vec<_>>().join(" ")); }
        }
    }
}
