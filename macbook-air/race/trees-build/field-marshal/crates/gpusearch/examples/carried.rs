//! One turn of a real game searched again: from an empty tree, and from the tree of the turn before carried over; and what one tick does.
//!   carried NETS MAP REPLAY.jsonl SEAT TICK MS
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::replay::parse_replay;
use victris_engine::state::Since;
use victris_engine::turn::RawTurn;
use victris_engine::State;
use victris_gpusearch::flow::{self, Chip, Flow, FlowHow, Lead};
use victris_gpusearch::Tables;
static NEVER: AtomicBool = AtomicBool::new(false);
fn main() {
    victris_gpusearch::rank::fast();
    let a: Vec<String> = std::env::args().skip(1).collect();
    let r = parse_replay(&std::fs::read_to_string(&a[2]).expect("the replay")).expect("a replay");
    let e = &r.engine;
    let (me, t, ms): (usize, usize, u64) = (a[3].parse().expect("seat"), a[4].parse().expect("tick"), a[5].parse().expect("ms"));
    let net = PvNet::load(&std::path::Path::new(&a[0]).join(format!("{}.json", a[1]))).expect("the map's network").widened();
    let mut states = Vec::new();
    let mut s = State { since: Since::new(me), ..e.new_match(r.seed) };
    for x in &r.ticks { states.push(s); e.step(&mut s, &x.turns); }
    println!("as played: tick {} hp {} {}; turns at {t}: {:?} | {:?}", s.tick, s.fighters[0].hp, s.fighters[1].hp, r.ticks[t].turns[0], r.ticks[t].turns[1]);
    for x in 0..2 { println!("fighter {x}: {:?}", states[t].fighters[x]); }
    println!("areas {:?}\nshots {:?}", states[t].areas(), states[t].projectiles());
    let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
    // every pair of turns by the engine and by the kernels' own step in C++: hp and result
    let tables = Tables::new(e, true).expect("a map of today's");
    for (name, look, group, fewest, most, corner) in [("live: f512 t8 known", true, 8, 512, 2048, 2u8), ("nothing known", false, 8, 512, 2048, 2), ("one by one", true, 1, 0, 1024, 2), ("one by one, nothing known", false, 1, 0, 1024, 2)] {
        let cfg = PvConfig { lead_at: 256, corner: [corner; 2], ..PvConfig::default() };
        let how = FlowHow { most, known: if look { 1 << 20 } else { 0 }, ..FlowHow::with_room(2_000_000) };
        let chip: Box<dyn Chip + Send> = flow::open(vec![(&net, Tables::new(e, true).expect("a map of today's"))], &how, 1024, false, &NEVER).expect("the GPU");
        let mut f = Flow::new(chip, &how);
        f.ahead_of(0);
        f.fewest = fewest;
        f.under_way(how.most);
        f.together(group, 128);
        f.chip.look_up(look);
        f.plant(0, &states[t], &cfg).unwrap_or_else(|w| panic!("{w:?}"));
        f.run(u32::MAX, Some(Instant::now() + Duration::from_millis(ms)), 2, Some(&Lead { e, cfg: &cfg, root: &states[t], net: None })).unwrap_or_else(|_| panic!("no answer"));
        let root = f.root();
        println!("\n{name}: value {:.3} from {} lines", f.value(), f.visits());
        let all: [u32; 2] = [0, 1].map(|x| root[x].iter().map(|l| l.1).sum());
        let order: [Vec<usize>; 2] = [0, 1].map(|x| { let mut o: Vec<usize> = (0..root[x].len()).collect(); o.sort_by_key(|i| std::cmp::Reverse(root[x][*i].1)); o });
        let deadly = |i: usize, j: usize| { let mut s = states[t]; e.step(&mut s, &[root[0][i].0, root[1][j].0]); (s.result.map(|r| r.winner), s.fighters[0].hp, s.fighters[1].hp) };
        // pairs the engine ends at once, and what the tree says of them
        let (mut pairs, mut lines, mut wrong, mut worst) = (0u32, 0u64, 0u32, Vec::new());
        for &i in &order[0] { for &j in &order[1] {
            let (over, a, b) = deadly(i, j);
            let (q, n) = f.pair(i, j);
            if let Some(w) = over {
                pairs += 1; lines += n as u64;
                let want = match w { Some(1) => 1.0, Some(2) => -1.0, _ => 0.0 };
                if n > 0 && (q - want).abs() > 0.01 { wrong += 1; }
                worst.push((n, i, j, q, want, a, b));
            }
        } }
        println!("  pairs that end the game at once by the engine: {pairs} of {}, lines there {lines}, {wrong} with another result in the tree", root[0].len() * root[1].len());
        worst.sort_by_key(|w| std::cmp::Reverse(w.0));
        for w in worst.iter().take(6) { println!("    {} lines, tree {:+.3}, engine {:+.0} (hp {}/{}): {:?} | {:?}", w.0, w.3, w.4, w.5, w.6, root[0][w.1].0, root[1][w.2].0); }
        for x in 0..2 { println!("  fighter {x}:"); for &i in order[x].iter().take(8) { let l = &root[x][i];
            // what its lines give if the other's turns came by their shares, from the pairs
            let (mut sum, mut met) = (0f64, 0u64);
            let mut fair = 0f64; let mut seen = 0f64;
            for (j, o) in root[1 - x].iter().enumerate() { let (q, n) = if x == 0 { f.pair(i, j) } else { f.pair(j, i) }; let q = if x == 0 { q } else { -q };
                sum += q as f64 * n as f64; met += n as u64; if n > 0 { let s = o.1 as f64 / all[1 - x].max(1) as f64; fair += s * q as f64; seen += s; } }
            println!("    {:5.1}% {:7} lines, value {:+.3}; from its pairs {:+.3} ({met} lines), with the other's shares {:+.3} (over {:.0}% of them): {:?}", 100.0 * l.1 as f64 / all[x].max(1) as f64, l.1, l.2, sum / met.max(1) as f64, fair / seen.max(1e-9), 100.0 * seen, l.0); } }
    }
    let _ = tables;
}
