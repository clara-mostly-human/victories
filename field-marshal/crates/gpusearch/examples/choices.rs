//! What the search chooses at positions of whole games, one core each, written out for a judge's file to be held against it:
//!   choices MAP NET.json AT_ONCE POSITIONS(first-last,...) LINES SEARCH...
//! SEARCH: NAME:WAITING:CAP:GUESSES:LINES ON THEIR WAY:ASKED:OUT:LEAST[:STORE:TOGETHER:HEAVY] (a batch is back once it was asked after
//! ASKED times), or NAME:waves:WIDTH:SHARE:FIRST:CAP:PAIR_N:SEQ[:GROW:SLOTS:LATE] for the search in waves (with SLOTS of the Neural
//! Engine's places a wave to fill, whose answers come LATE waves later), NAME:gpuwaves:.. for the same on the GPU, one position at a time. ROOT lines have both fighters' turns with their lines and results. ROOM: turns a position has room for (80).
//! LEADS=1 in the environment: with the shots ahead and round corners that the bot has.
//! BOTH=1 in the environment: two waves at once (`WaveHow::both`).
use std::fmt::Write;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, PvConfig, Rng, Search};
use victris_engine::state::FState;
use victris_engine::{Engine, RawTurn, State};
use victris_gpusearch::flow::{Chip, Flow, FlowHow, Lead, Slow};
use victris_gpusearch::wave::{self, Sea, WaveHow, Waves};
use victris_gpusearch::Tables;

fn told(name: &str, p: usize, what: &str, lines: u32, depth: f64, root: &[Vec<(RawTurn, u32, f32)>; 2]) -> String {
    let mut out = format!("TOLD {name} {p} {what}\n");
    for x in 0..2 {
        let total: f64 = root[x].iter().map(|t| t.1 as f64).sum();
        let over = |share: f64| root[x].iter().filter(|t| t.1 as f64 >= share * total).count();
        let top = (0..root[x].len()).max_by_key(|&i| root[x][i].1).unwrap();
        write!(out, "LOOK {name} {p} {x} {lines} {depth:.4} 0 {} {} {} {:.5} 0 0 0 {}\nROOT {name} {p} {x}", root[x].len(), over(0.01), over(0.05), root[x][top].1 as f64 / total, root[x][top].0.pack().unwrap()).unwrap();
        for t in &root[x] {
            write!(out, " {}:{}:{:.6}", t.0.pack().unwrap(), t.1, t.2).unwrap();
        }
        out.push('\n');
    }
    out
}
type Way = [(State, [RawTurn; 2])];
fn leads() -> bool { std::env::var("LEADS").is_ok_and(|v| v != "0") }
fn config() -> PvConfig { if leads() { PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() } } else { PvConfig::default() } }
fn waves<C: Sea>(q: &mut Waves<C>, e: &Engine, name: &str, p: usize, way: &Way, s: &State, lines: u32, ahead: usize) -> String {
    let (cfg, mut on) = (config(), false);
    for (was, pair) in way {
        if !on { q.plant(0, was, &cfg).unwrap(); }
        q.aim(was, &cfg);
        q.run(lines, None, ahead, leads().then_some(&Lead { e, cfg: &cfg, root: was, net: None })).unwrap();
        on = q.advance(pair, &cfg);
    }
    if !on { q.plant(0, s, &cfg).unwrap(); }
    q.aim(s, &cfg);
    q.run(lines, None, ahead, leads().then_some(&Lead { e, cfg: &cfg, root: s, net: None })).unwrap();
    q.quiet();
    let (t, root) = (q.told(), q.root());
    let steps: f64 = q.sea.store().nodes[..t.nodes as usize].iter().map(|d| d.n as f64).sum();
    told(name, p, &format!("lines {} waves {} positions {} with lists {} moved {} stopped {} met {} capped {} again {} rows {} alone {} deepest {} away {} position {:08x}", t.lines, t.waves, t.nodes, t.grown, q.moved.0, t.stopped, t.met, t.capped, t.again, t.rows, t.steps, t.deep, t.gone, format!("{s:?}").bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32))), t.lines, steps / t.lines as f64, &root)
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (e, net) = (Engine::shipped(&a[0]), PvNet::load(std::path::Path::new(&a[1])).unwrap());
    let wide = PvNet::load(std::path::Path::new(&a[1])).unwrap().widened();
    let (at_once, lines): (usize, u32) = (a[2].parse().unwrap(), a[4].parse().unwrap());
    let ps: Vec<usize> = a[3].split(',').flat_map(|r| { let (f, l) = r.split_once('-').unwrap_or((r, r)); f.parse().unwrap()..=l.parse().unwrap() }).collect();
    let next = AtomicUsize::new(0);
    // (BEFORE=4 in the environment: the tree is kept over the 4 turns that led to the position, with as many lines each)
    let before: usize = std::env::var("BEFORE").map_or(0, |b| b.parse().unwrap());
    // (as differ.rs has it: the same positions)
    let start = |p: usize| -> (State, Vec<(State, [RawTurn; 2])>) {
        let mut rng = Rng::new(4000 + p as u64);
        loop {
            let mut way = Vec::new();
            let (mut s, to) = (e.new_match(rng.below(100_000) as i64), 10 + rng.below(250) as i32);
            while s.result.is_none() && (s.tick < to || !(0..2).all(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle)) {
                let mut q = Search::new(&e, &net, PvConfig::default());
                q.iterate(&s, 60);
                let r = q.root();
                let pair = [0, 1].map(|x| pick(&r[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 0.5, &mut rng));
                way.push((s, pair));
                e.step(&mut s, &pair);
            }
            if s.result.is_none() { return (s, way.split_off(way.len().saturating_sub(before))); }
        }
    };
    std::thread::scope(|sc| {
        for _ in 0..at_once {
            sc.spawn(|| {
                #[cfg(gpusearch)]
                let mut oceans = std::collections::HashMap::new();
                loop {
                let Some(&p) = ps.get(next.fetch_add(1, SeqCst)) else { break };
                let (s, way) = start(p);
                for set in &a[5..] {
                    let f: Vec<&str> = set.split(':').collect();
                    let n = |i: usize| f[i].parse::<usize>().unwrap();
                    if f[1].ends_with("waves") {
                        let r = |i: usize| f[i].parse::<f32>().unwrap();
                        let how = WaveHow { width: n(2) as u32, share: r(3), first: n(4) as u32, cap: r(5), pair_n: n(6) as u32, seq: n(7) as u32, grow: f.get(8).map_or(r(5), |v| v.parse().unwrap()), known: 1 << 18, fill: std::env::var("FILL").map_or(0, |v| v.parse().unwrap()), both: std::env::var("BOTH").is_ok_and(|v| v != "0"), ..WaveHow::with_room(2 * lines + 60_000) };
                        let tables = Tables::new(&e, leads() || f[1] == "gpuwaves").unwrap();
                        #[cfg(gpusearch)]
                        if f[1] == "gpuwaves" {
                            let q = oceans.entry(set.clone()).or_insert_with(|| Waves::new(victris_gpusearch::ocean::Ocean::open(vec![(&wide, tables)], &how).unwrap(), &how));
                            print!("{}", waves(q, &e, f[0], p, &way, &s, lines, 2));
                            continue;
                        }
                        let mut slow = wave::Slow::new(vec![(&wide, tables)], &how);
                        slow.engine = f.get(9).map(|v| (v.parse().unwrap(), n(10) as u32));
                        print!("{}", waves(&mut Waves::new(slow, &how), &e, f[0], p, &way, &s, lines, 1));
                        continue;
                    }
                    let nodes = f.get(8).map_or(3 * lines + 9000, |v| v.parse().unwrap()); let room = std::env::var("ROOM").map_or(80, |r| r.parse::<u32>().unwrap());
                    let how = FlowHow { most: n(1) as u32, cap: f[2].parse().unwrap(), kids: n(3) as u32, walkers: n(4) as u32, max_nodes: nodes, max_acts: nodes * room / 8 * 8, together: f.get(9).map_or(1, |v| v.parse().unwrap()), heavy: f.get(10).map_or(128, |v| v.parse().unwrap()), ..FlowHow::with_room(nodes) };
                    let mut q = Flow::new(Slow::new(vec![(&wide, Tables::new(&e, leads()).unwrap())], &how, 512, n(5)), &how);
                    q.least = f[7].parse().unwrap();
                    let (cfg, mut on) = (config(), false);
                    for (was, pair) in &way {
                        if !on { q.plant(0, was, &cfg).unwrap(); }
                        q.aim(was, &cfg);
                        q.run(lines, None, n(6), leads().then_some(&Lead { e: &e, cfg: &cfg, root: was, net: None })).unwrap();
                        on = q.advance(pair, &cfg);
                    }
                    if !on { q.plant(0, &s, &cfg).unwrap(); }
                    q.aim(&s, &cfg);
                    q.run(lines, None, n(6), leads().then_some(&Lead { e: &e, cfg: &cfg, root: &s, net: None })).unwrap();
                    let (t, made, _) = q.told();
                    let root = q.root();
                    let depth = { let d = q.chip.tree().0; d[..made as usize].iter().map(|d| d.n as f64).sum::<f64>() / t.lines as f64 };
                    let what = format!("lines {} walks {} batches {} positions {} moved {} joined {} ms a move {:.1}", t.lines, t.walks, q.batches, q.worked, q.moved.0, t.joined, 1e3 * q.moved.1 / q.moved.0.max(1) as f64);
                    print!("{}", told(f[0], p, &what, t.lines as u32, depth, &root));
                }
                }
            });
        }
    });
}
