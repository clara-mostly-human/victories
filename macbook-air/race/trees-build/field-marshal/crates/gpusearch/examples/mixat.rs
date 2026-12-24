//! What the mix at the end of a move (`mixturn`) is sure of in its own table, and what against every turn of the other fighter's list.
//!   mixat NETS LIST OUT MS FLOOR      (LIST as for `turns`; FLOOR: lines for each pair outside the table)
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
use victris_gpusearch::flow::{self, Chip, Flow, FlowHow, Lead};
use victris_gpusearch::Tables;
static NEVER: AtomicBool = AtomicBool::new(false);
fn ended(s: &State) -> Option<f32> { s.result.map(|r| match r.winner { Some(1) => 1.0, Some(2) => -1.0, _ => 0.0 }) }
fn main() {
    victris_gpusearch::rank::fast();
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (ms, floor): (u64, u32) = (a[3].parse().expect("ms"), a[4].parse().expect("floor"));
    let have = std::fs::read_to_string(&a[2]).unwrap_or_default();
    let list: Vec<Vec<String>> = std::fs::read_to_string(&a[1]).expect("the list").lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')).map(|l| l.split_whitespace().map(String::from).collect()).collect();
    let name = |f: &str| f.rsplit('/').next().unwrap().trim_end_matches(".jsonl").to_string();
    let list: Vec<&Vec<String>> = list.iter().filter(|l| !have.contains(&format!("{} {} ", &name(&l[1])[..8], l[3]))).collect();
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
    let mut f = Flow::new(chip, &how);
    f.ahead_of(0);
    f.fewest = 512;
    f.under_way(how.most);
    f.together(8, 128);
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
        let how = mixturn::How { read: if l[0] == "columns-21" { 1.0 } else { 0.7 }, ..Default::default() };
        let cell = |f: &mut Flow<Box<dyn Chip + Send>>, i: usize, j: usize| f.pair(i, j);
        let tree = std::cell::RefCell::new(&mut f);
        let get = |i: usize, j: usize| cell(&mut **tree.borrow_mut(), i, j);
        let Some(table) = mixturn::Table::of(e, root, &lists, me, &how, &get) else { out.write_all(format!("{} {} {t} no table\n", l[0], name(&l[1])).as_bytes()).unwrap(); continue };
        tree.borrow_mut().fill_pairs(&table.pairs(), how.floor, u32::MAX, Some(Instant::now() + Duration::from_millis(ms * 7 / 100)), 2).unwrap_or(0);
        let Some(mix) = table.solve(&how, &get) else { out.write_all(format!("{} {} {t} not known well enough\n", l[0], name(&l[1])).as_bytes()).unwrap(); continue };
        let pair = |i: usize, j: usize| if me == 0 { (i, j) } else { (j, i) };
        let over = |i: usize, j: usize| { let mut s = *root; let (a, b) = pair(i, j); e.step(&mut s, &[lists[0][a].0, lists[1][b].0]); ended(&s).map(|v| if me == 0 { v } else { -v }) };
        let open: Vec<(usize, usize)> = mix.shares.iter().flat_map(|x| (0..lists[1 - me].len()).map(move |j| (x.0, j))).filter(|p| over(p.0, p.1).is_none()).map(|p| pair(p.0, p.1)).collect();
        tree.borrow_mut().fill_pairs(&open, floor, floor * open.len() as u32, None, 2).unwrap_or(0);
        let worth = |j: usize| mix.shares.iter().map(|x| x.1 * over(x.0, j).unwrap_or_else(|| { let (a, b) = pair(x.0, j); let v = get(a, b).0; if me == 0 { v } else { -v } })).sum::<f32>();
        let least = |js: &[usize]| js.iter().map(|j| (*j, worth(*j))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        let everything: Vec<usize> = (0..lists[1 - me].len()).collect();
        let (within, all) = (least(&table.theirs), least(&everything));
        let own = if me == 0 { value } else { -value };
        let show = |r: &victris_engine::turn::RawTurn| format!("{r:?}").replace("RawTurn ", "").replace(", shout: None", "").replace("attack: Named { attack: 2, target: Missing }", "PUSH");
        out.write_all(format!("{} {} {t} hp {}/{} said {own:+.3} | sure of {:+.3} in the table of {} x {}, {:+.3} against all {} | sends {} | worst answer {} ({}, {:.3}% of its lines)\n", l[0], &name(&l[1])[..8], s.fighters[me].hp, s.fighters[1 - me].hp, within.1, table.ours.len(), table.theirs.len(), all.1, everything.len(),
            mix.shares.iter().map(|x| format!("{:.2} {}", x.1, show(&lists[me][x.0].0))).collect::<Vec<_>>().join("; "), show(&lists[1 - me][all.0].0), if table.theirs.contains(&all.0) { "in the table" } else { "NOT in the table" }, 100.0 * lists[1 - me][all.0].1 as f64 / lines as f64).as_bytes()).unwrap();
    }
}
