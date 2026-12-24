//! Do the two fighters' choices fall into step? What the search says of a position beside the table of its root's turns, solved.
//!   instep NETS MAP REPLAY.jsonl SEAT MS TICK,TICK,.. [WEIGH ..]     (WEIGH: `Flow::weighing`, 0 none)
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use victris_engine::mixturn;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::replay::parse_replay;
use victris_engine::state::Since;
use victris_engine::State;
use victris_gpusearch::flow::{self, Chip, Flow, FlowHow, Lead};
use victris_gpusearch::Tables;
static NEVER: AtomicBool = AtomicBool::new(false);
fn ended(s: &State) -> Option<f32> { s.result.map(|r| match r.winner { Some(1) => 1.0, Some(2) => -1.0, _ => 0.0 }) }
fn main() {
    victris_gpusearch::rank::fast();
    let a: Vec<String> = std::env::args().skip(1).collect();
    let r = parse_replay(&std::fs::read_to_string(&a[2]).expect("the replay")).expect("a replay");
    let e = &r.engine;
    let (me, ms): (usize, u64) = (a[3].parse().expect("seat"), a[4].parse().expect("ms"));
    let net = PvNet::load(&std::path::Path::new(&a[0]).join(format!("{}.json", a[1]))).expect("the map's network").widened();
    let mut states = Vec::new();
    let mut s = State { since: Since::new(me), ..e.new_match(r.seed) };
    for x in &r.ticks { states.push(s); e.step(&mut s, &x.turns); }
    let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
    let how = FlowHow { most: 2048, known: 1 << 20, ..FlowHow::with_room(2_000_000) };
    let chip: Box<dyn Chip + Send> = flow::open(vec![(&net, Tables::new(e, true).expect("a map of today's"))], &how, 1024, false, &NEVER).expect("the GPU");
    let mut f = Flow::new(chip, &how);
    f.ahead_of(0);
    f.fewest = 512;
    f.under_way(how.most);
    f.together(8, 128);
    f.chip.look_up(true);
    let weighs: Vec<u32> = if a.len() > 6 { a[6..].iter().map(|x| x.parse().expect("lines")).collect() } else { vec![0] };
    for t in a[5].split(',').map(|t| t.parse::<usize>().expect("tick")) { for &w in &weighs {
        let root = &states[t];
        f.weighing(w);
        f.plant(0, root, &cfg).unwrap_or_else(|w| panic!("{w:?}"));
        let lead = Lead { e, cfg: &cfg, root, net: None };
        f.run(u32::MAX, Some(Instant::now() + Duration::from_millis(ms)), 2, Some(&lead)).unwrap_or_else(|_| panic!("no answer"));
        let (lists, value, lines) = (f.root(), f.value(), f.visits());
        // the kernels' step on the chip against the engine: every pair of the root's turns that is in the tree
        let (mut looked, mut ends, mut wrong) = (0, 0, 0);
        {
            let n = f.told().1;
            let top = f.chip.tree().0[..n].iter().position(|d| d.parent == u32::MAX).unwrap_or(0) as u32;
            let nodes: Vec<(u32, u32, i16, i16)> = { let (d, p, _, _) = f.chip.tree(); (0..n).filter(|i| d[*i].parent == top && d[*i].q != 0).map(|i| (d[i].pair, d[i].result, p[i].f[0].hp as i16, p[i].f[1].hp as i16)).collect() };
            for (pair, result, h0, h1) in nodes {
                let (i, j) = ((pair >> 16) as usize, (pair & 0xffff) as usize);
                let mut s = *root;
                e.step(&mut s, &[lists[0][i].0, lists[1][j].0]);
                let want = s.result.map_or(0, |r| match r.winner { Some(1) => 1, Some(2) => 2, _ => 3 });
                looked += 1;
                ends += (want != 0) as u32;
                if want != result || h0 != s.fighters[0].hp as i16 || h1 != s.fighters[1].hp as i16 { wrong += 1; }
            }
        }
        let order: [Vec<usize>; 2] = [0, 1].map(|x| { let mut o: Vec<usize> = (0..lists[x].len()).filter(|i| lists[x][*i].1 > 0).collect(); o.sort_by_key(|i| std::cmp::Reverse(lists[x][*i].1)); o });
        // the table: 14 turns of each side, 300 lines a pair, those that end the game by the engine
        let tops = [0, 1].map(|x| order[x][..order[x].len().min(14)].to_vec());
        let over = |i: usize, j: usize| { let mut s = *root; e.step(&mut s, &[lists[0][i].0, lists[1][j].0]); ended(&s) };
        let open: Vec<(usize, usize)> = tops[0].iter().flat_map(|i| tops[1].iter().map(move |j| (*i, *j))).filter(|p| over(p.0, p.1).is_none()).collect();
        let more = f.fill_pairs(&open, 300, 400_000, None, 2).unwrap_or(0);
        let (rows, cols) = (tops[0].len(), tops[1].len());
        let mut few = 0;
        let m: Vec<f32> = tops[0].iter().flat_map(|i| tops[1].iter().map(move |j| (*i, *j))).map(|(i, j)| over(i, j).unwrap_or_else(|| { let c = f.pair(i, j); few += (c.1 < 75) as u32; c.0 })).collect();
        let back: Vec<f32> = (0..cols).flat_map(|c| (0..rows).map(move |r| (r, c))).map(|(r, c)| -m[r * cols + c]).collect();
        let (x, y) = (mixturn::solve(&m, rows, cols), mixturn::solve(&back, cols, rows));
        let worth: f32 = (0..rows).map(|r| (0..cols).map(|c| x[r] * y[c] * m[r * cols + c]).sum::<f32>()).sum();
        let all: [f32; 2] = [0, 1].map(|x| tops[x].iter().map(|i| lists[x][*i].1 as f32).sum());
        let free: f32 = (0..rows).map(|r| (0..cols).map(|c| lists[0][tops[0][r]].1 as f32 / all[0] * lists[1][tops[1][c]].1 as f32 / all[1] * m[r * cols + c]).sum::<f32>()).sum();
        println!("tick {t} hp {}/{} weigh {w}: said {value:+.3} from {lines} lines | its own shares, each side by itself {free:+.3} | table solved {worth:+.3} ({rows} x {cols}, {} open, {more} lines more, {few} with under 75) | step: {looked} pairs, {ends} end, {wrong} wrong", root.fighters[0].hp, root.fighters[1].hp, open.len());
        if a[5].contains(',') { continue; }
        for (x, mix) in [(0, &x), (1, &y)] {
            println!("  fighter {x}: share of lines, value said; share when solved");
            for (k, i) in tops[x].iter().enumerate() { let l = &lists[x][*i]; println!("    {:5.1}% {:+.3} | {:5.1}%  {:?}", 100.0 * l.1 as f32 / lines as f32, l.2, 100.0 * mix[k], l.0); }
        }
        println!("  the table, for fighter 0:");
        for r in 0..rows { println!("    {}", (0..cols).map(|c| format!("{:+.2}", m[r * cols + c])).collect::<Vec<_>>().join(" ")); }
    } }
}
