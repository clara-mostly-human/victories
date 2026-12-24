//! What the mix at the end of a move (`mixturn`) is sure of in its own table, and what against every turn of the other fighter's list.
//! Four ways to choose the answers in the table, all judged against every answer with at least FLOOR lines: as it is (`answers` 3), the best answer to each of
//! ours (6), answers added until none does better against the mix, every answer.
//!   mixways NETS LIST OUT MS FLOOR      (LIST as for `turns`; FLOOR: lines for each pair in the judging table)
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
        let own = if me == 0 { value } else { -value };
        let (read, gain, handicap, floor_in) = (if l[0] == "columns-21" { 1.0f32 } else { 0.7 }, 0.05f32, 0.02f32, 1000u32);
        let tree = std::cell::RefCell::new(&mut f);
        let get = |i: usize, j: usize| { let (a, b) = if me == 0 { (i, j) } else { (j, i) }; let (v, n) = tree.borrow_mut().pair(a, b); (if me == 0 { v } else { -v }, n) };
        let over = |i: usize, j: usize| { let mut s = *root; let (a, b) = if me == 0 { (i, j) } else { (j, i) }; e.step(&mut s, &[lists[0][a].0, lists[1][b].0]); ended(&s).map(|v| if me == 0 { v } else { -v }) };
        // our turns, and the answers as `Table::of` takes them
        let top = |x: usize, k: usize| { let mut v: Vec<usize> = (0..lists[x].len()).filter(|i| lists[x][*i].1 > 0).collect(); v.sort_by_key(|i| std::cmp::Reverse(lists[x][*i].1)); v.truncate(k); v };
        let mut ours = top(me, 6);
        let first = lists[me][ours[0]].1 as f32;
        ours.retain(|i| lists[me][*i].1 as f32 >= 0.02 * first);
        let all: Vec<usize> = (0..lists[1 - me].len()).collect();
        let answers = |k: usize| { let mut t = top(1 - me, 6); for &i in ours.iter().take(k) {
            if let Some((j, _)) = all.iter().map(|&j| (j, get(i, j))).filter(|c| c.1 .1 >= 40).min_by(|a, b| a.1 .0.total_cmp(&b.1 .0)) { if !t.contains(&j) { t.push(j); } } } t };
        if ours.len() < 2 || answers(3).len() < 2 { out.write_all(format!("{} {} {t} no table\n", l[0], &name(&l[1])[..8]).as_bytes()).unwrap(); continue; }
        let until = |ms: f64| Some(Instant::now() + Duration::from_secs_f64(ms / 1000.0));
        let fill = |is: &[usize], js: &[usize], floor: u32, stop: Option<Instant>| { let p: Vec<(usize, usize)> = is.iter().flat_map(|i| js.iter().map(move |j| (*i, *j))).filter(|p| over(p.0, p.1).is_none()).map(|(i, j)| if me == 0 { (i, j) } else { (j, i) }).collect(); let n = p.len() as u32; tree.borrow_mut().fill_pairs(&p, floor, floor.saturating_mul(n.max(1)), stop, 2).unwrap_or(0) };
        let val = |i: usize, j: usize| over(i, j).unwrap_or_else(|| get(i, j).0);
        // `Table::solve`
        let solve = |js: &[usize]| -> Vec<f32> {
            let (rows, cols) = (ours.len(), js.len());
            let sq: Vec<f32> = js.iter().map(|j| (lists[1 - me][*j].1 as f32).powi(2)).collect();
            let sum: f32 = sq.iter().sum::<f32>().max(1.0);
            let mut m = Vec::new();
            for (r, &i) in ours.iter().enumerate() {
                let row: Vec<f32> = js.iter().map(|&j| val(i, j) - if r == 0 { 0.0 } else { handicap }).collect();
                let usual: f32 = row.iter().zip(&sq).map(|(v, o)| v * o / sum).sum();
                m.extend(row.iter().map(|v| read * v + (1.0 - read) * usual));
            }
            let sure = |x: &[f32]| (0..cols).map(|c| (0..rows).map(|r| x[r] * m[r * cols + c]).sum::<f32>()).fold(f32::MAX, f32::min);
            let mut plain = vec![0.0; rows]; plain[0] = 1.0;
            let mut x = mixturn::solve(&m, rows, cols);
            if sure(&x) - sure(&plain) < gain { x = plain; }
            x.iter_mut().filter(|v| **v < 0.02).for_each(|v| *v = 0.0);
            let s: f32 = x.iter().sum(); x.iter().map(|v| v / s).collect()
        };
        let mut ways: Vec<(&str, Vec<f32>, f64, usize)> = Vec::new();
        for (what, k) in [("3", 3), ("6", 6)] {
            let c = Instant::now(); let js = answers(k); fill(&ours, &js, floor_in, until(ms as f64 * 0.07)); let x = solve(&js); ways.push((what, x, c.elapsed().as_secs_f64() * 1e3, js.len()));
        }
        { // answers are added while one of the whole list does better against the mix than all in the table
            let c = Instant::now(); let mut js = answers(3); let mut x = solve(&js);
            for _ in 0..4 {
                let sent: Vec<usize> = ours.iter().zip(&x).filter(|p| *p.1 > 0.0).map(|p| *p.0).collect();
                fill(&sent, &all, 100, until(20.0));
                let worth = |j: usize| ours.iter().zip(&x).filter(|p| *p.1 > 0.0).map(|(&i, w)| w * val(i, j)).sum::<f32>();
                let have = js.iter().map(|j| worth(*j)).fold(f32::MAX, f32::min);
                let Some(best) = all.iter().copied().filter(|j| !js.contains(j)).min_by(|a, b| worth(*a).total_cmp(&worth(*b))) else { break };
                if worth(best) >= have - 0.02 { break; }
                js.push(best); fill(&ours, &[best], 300, until(20.0)); x = solve(&js);
            }
            ways.push(("added", x, c.elapsed().as_secs_f64() * 1e3, js.len()));
        }
        fill(&ours, &all, floor, None);
        ways.push(("all", solve(&all), 0.0, all.len()));
        let judge = |x: &[f32]| all.iter().map(|&j| (j, ours.iter().zip(x).map(|(&i, w)| if *w > 0.0 { w * val(i, j) } else { 0.0 }).sum::<f32>())).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        let few = ours.iter().flat_map(|i| all.iter().map(move |j| (*i, *j))).filter(|p| over(p.0, p.1).is_none() && get(p.0, p.1).1 < floor / 4).count();
        let show = |r: &victris_engine::turn::RawTurn| format!("{r:?}").replace("RawTurn ", "").replace(", shout: None", "").replace("attack: Named { attack: 2, target: Missing }", "PUSH");
        let mut plain = vec![0.0; ours.len()]; plain[0] = 1.0;
        let js = answers(3);
        let text = format!("{} {} {t} hp {}/{} said {own:+.3} ours {} all {} few {few} | search's own {:+.3}{}\n", l[0], &name(&l[1])[..8], s.fighters[me].hp, s.fighters[1 - me].hp, ours.len(), all.len(), judge(&plain).1,
            ways.iter().map(|w| { let b = judge(&w.1); format!(" | {} {:+.3} {:.0}ms {}cols {}mix", w.0, b.1, w.2, w.3, w.1.iter().filter(|v| **v > 0.0).count()) }).collect::<String>());
        let b = judge(&ways[0].1);
        let more = format!("    today sends {}; worst answer {} {}, {:.3}% of its lines\n", ours.iter().zip(&ways[0].1).filter(|p| *p.1 > 0.0).map(|(i, w)| format!("{w:.2} {}", show(&lists[me][*i].0))).collect::<Vec<_>>().join("; "), show(&lists[1 - me][b.0].0), if js.contains(&b.0) { "in the table" } else { "NOT in the table" }, 100.0 * lists[1 - me][b.0].1 as f64 / lines as f64);
        out.write_all((text + &more).as_bytes()).unwrap();
    }
}
