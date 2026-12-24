//! Trees in a forest against the live search's loop (`lines`): on real positions, with one line at a time, the same turns get the same lines, also after shots ahead of
//! a moving target and after the tree has moved on with the game. Not to the line: the forest keeps what the network said in ten bits a kind of turn and a value
//! in 4096ths, and of two turns as good as each other the other one is taken then. The yardstick is `lines` itself with every weight of the network off by up to
//! a part in two thousand, which is what half precision does to a number.

use std::sync::{Arc, Mutex, MutexGuard};
use victris_engine::pvnet::{turns_full, PvNet};
use victris_engine::pvsearch::{aims_of, lead_turns, widen, Act, Onward, PvConfig, Rng};
use victris_engine::state::Since;
use victris_engine::{Engine, RawTurn, State};
use victris_forest::forest::{alone, Forest, How, Mind, Tree};
use victris_forest::open;
use victris_gpusearch::flow::{FlowHow, Lead, Slow};
use victris_gpusearch::lines::{Lines, Rules};
use victris_gpusearch::tree::GAct;
use victris_gpusearch::{GAims, Tables};

/// The folder with 512x256 networks as MAP.json, for a Mac: the trees are on its GPU then. Without it they are on the processor, and the networks small ones.
fn nets() -> Option<std::path::PathBuf> { std::env::var_os("GPUSEARCH_NETS").map(|d| d.into()) }
fn net_of(map: &str) -> PvNet {
    let dir = nets().unwrap_or(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv"));
    PvNet::load(&dir.join(format!("{map}.json"))).unwrap().widened()
}
/// The same network with every weight off by up to a part in two thousand.
fn nearly(net: &PvNet) -> PvNet {
    let (mut near, mut rng) = (net.widened(), Rng::new(3));
    near.w.iter_mut().for_each(|w| *w *= 1.0 + (rng.unit() as f32 - 0.5) / 1024.0);
    near.widened()
}
/// As the training games are searched.
fn config(map: &str) -> PvConfig {
    let wide = map != "arena-21";
    PvConfig { even_root: 0.25, lead_at: 256, lanes: true, corner: [if wide { 3 } else { 0 }; 2], reach: true, whole: true, dodge: wide, dodge_into: wide, ..PvConfig::default() }
}
fn forest(e: &Engine, cfg: &PvConfig, most: usize, lines: usize) -> Arc<Forest> {
    let how = How { store: 1 << 28, trees: 64, streams: 2, lines, most, ring: 1 << 16, ..How::default() };
    if nets().is_some() { open(how, e, cfg.c, cfg.fpu, cfg.even).unwrap() } else { alone(how, Tables::new(e, true).unwrap(), cfg.c, cfg.fpu, cfg.even) }
}

/// On a Mac one test at a time: each has a store and networks of its own on the chip, and all eight together take more memory than a Mac that also does other
/// work has to spare. (On the processor they are small.)
fn one_at_a_time() -> Option<MutexGuard<'static, ()>> {
    static CHIP: Mutex<()> = Mutex::new(());
    // (a test that failed leaves nothing behind that the next one could trip over)
    nets().map(|_| CHIP.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Both fighters' turns with their lines.
type Root = [Vec<(RawTurn, u32)>; 2];
fn best(r: &Root) -> [RawTurn; 2] { [0, 1].map(|x| r[x].iter().max_by_key(|a| a.1).unwrap().0) }
/// The part of the lines that went to other turns, of the fighter where it is larger. (Turns with the same share may stand in either order, and which shots ahead there
/// are hangs on where the lines went.)
fn apart(a: &Root, b: &Root) -> f64 {
    let part = |l: &[(RawTurn, u32)], t: &RawTurn| l.iter().filter(|a| a.0 == *t).map(|a| a.1).sum::<u32>() as f64 / l.iter().map(|a| a.1).sum::<u32>().max(1) as f64;
    (0..2).map(|x| a[x].iter().map(|t| (part(&a[x], &t.0) - part(&b[x], &t.0)).max(0.0)).sum()).fold(0.0, f64::max)
}

/// The live search's loop, one line at a time.
type Live<'a> = Lines<Slow<'a>>;
fn live<'a>(e: &Engine, net: &'a PvNet, cfg: &PvConfig) -> Live<'a> {
    let how = FlowHow { most: 1, even: cfg.even, kids: 0, ..FlowHow::with_room(60_000) };
    Lines::new(Slow::new(vec![(net, Tables::new(e, true).unwrap())], &how, 16, 1), &Rules::new(cfg, 1, how.max_nodes, how.max_acts))
}
fn live_root(l: &Live) -> Root { l.root().map(|l| l.iter().map(|a| (a.0, a.1)).collect()) }

/// A search in the forest, with what the live one has around its loop.
struct Search<'a> { e: &'a Engine, cfg: PvConfig, tree: Tree }
impl<'a> Search<'a> {
    /// The root as `lines` has it: its lists with their shares, and its value.
    fn new(e: &'a Engine, mind: &Arc<Mind>, stream: usize, net: &PvNet, cfg: &PvConfig, s: &State) -> Search<'a> {
        let mut l = live(e, net, cfg);
        l.plant(0, s, cfg).unwrap();
        let (tiles, corner) = aims_of(cfg, s);
        let acts = l.root_lists().map(told);
        let tree = mind.plot(stream).plant(s, GAims::new(&tiles, corner), l.at(0).v, [&acts[0], &acts[1]], 1000).unwrap();
        Search { e, cfg: cfg.clone(), tree }
    }
    fn lists(&self) -> [Vec<Act>; 2] { self.tree.root().3.map(|l| l.iter().map(|a| Act::of(a.code, a.prior, a.n, a.w)).collect()) }
    fn edit(&mut self, change: impl FnOnce(&mut [Vec<Act>; 2])) {
        let mut l = self.lists();
        change(&mut l);
        let l = l.map(told);
        self.tree.relist([&l[0], &l[1]]);
    }
    /// `lines` more; shots ahead come at 256 lines, 512 and so on.
    fn run(&mut self, s: &State, lines: u32) {
        let (mut onward, mut led) = (Onward::default(), 0);
        let stop = self.tree.root().0 + lines;
        loop {
            let n = self.tree.root().0;
            if self.cfg.lead_at > 0 && n >= self.cfg.lead_at && (led == 0 || n >= 2 * led) {
                led = n;
                let (e, cfg) = (self.e, self.cfg.clone());
                self.edit(|l| lead_turns(e, None, &cfg, s, l, &mut onward));
            }
            if n >= stop { break; }
            let next = if self.cfg.lead_at == 0 { stop } else if led == 0 { self.cfg.lead_at } else { 2 * led };
            self.tree.send(next.min(stop));
            self.tree.wait();
        }
    }
    fn place(&self, turns: &[RawTurn; 2]) -> Option<u32> {
        let l = self.lists();
        Some((l[0].iter().position(|a| a.turn() == turns[0])? as u32) << 16 | l[1].iter().position(|a| a.turn() == turns[1])? as u32)
    }
    /// The turns are played.
    fn advance(&mut self, turns: &[RawTurn; 2]) -> bool {
        if !self.place(turns).is_some_and(|pair| self.tree.step(pair, 1000)) { return false; }
        let (even, wide) = (self.cfg.even, self.cfg.even_root);
        self.edit(|l| widen(l, even, wide));
        true
    }
    fn root(&self) -> Root { self.lists().map(|l| l.iter().map(|a| (a.turn(), a.n)).collect()) }
    fn value(&self) -> f32 { let (n, w, v, _) = self.tree.root(); (w + v) / (1 + n) as f32 }
}
fn told(l: Vec<Act>) -> Vec<GAct> { l.iter().map(|a| GAct { code: a.code(), prior: a.prior, n: a.n, w: a.w }).collect() }

/// Positions of games in which any turn is played, one of `every` ticks. `seen`: the network is told what a fighter has not seen for how long.
fn positions(e: &Engine, games: std::ops::Range<i64>, every: usize) -> Vec<State> {
    let (mut rng, mut buf, mut all) = (Rng::new(5), Vec::new(), Vec::new());
    for g in games {
        let mut s = e.new_match(g);
        if g % 3 > 0 { s.since = Since::new(g as usize % 2); }
        for t in 0..40 {
            if t % every == every / 2 { all.push(s); }
            let pair = [0, 1].map(|x| { turns_full(e, &s, x, &[None; 3], 0, &mut buf); buf[rng.below(buf.len())] });
            e.step(&mut s, &pair);
            if s.result.is_some() { break; }
        }
    }
    all
}

/// The same lines as `lines`: from a new tree, and from the one that the next tick goes on with.
fn the_same_lines(map: &str) {
    let _one = one_at_a_time();
    let (e, net, cfg, lines) = (Engine::shipped(map), net_of(map), config(map), 900);
    let near = nearly(&net);
    let f = forest(&e, &cfg, 1, 256);
    let mind = f.mind(&net).unwrap();
    let (mut all, mut kept, mut same, mut off, mut yard, mut worst) = (0, 0, [0; 2], 0.0, 0.0, 0f64);
    for (i, start) in positions(&e, 0..6, 10).into_iter().enumerate() {
        let mut s = start;
        let mut theirs = [live(&e, &net, &cfg), live(&e, &near, &cfg)];
        theirs.iter_mut().for_each(|l| l.plant(0, &s, &cfg).unwrap());
        let mut ours = Search::new(&e, &mind, i, &net, &cfg, &s);
        for tick in 0..2 {
            for l in &mut theirs { assert_eq!(l.run(lines, None, 1, Some(&Lead { e: &e, cfg: &cfg, root: &s, net: None })), Ok(lines)); }
            let had = ours.tree.root().0;
            ours.run(&s, lines);
            assert_eq!(ours.tree.root().0, had + lines, "{map} position {i} tick {tick}");
            let (want, have, by) = (live_root(&theirs[0]), ours.root(), live_root(&theirs[1]));
            assert!((0..2).all(|x| have[x].iter().map(|a| a.1).sum::<u32>() == had + lines), "{map} position {i} tick {tick}: lines that went on with no turn");
            let (d, y) = (apart(&want, &have), apart(&want, &by));
            (all, off, yard, worst) = (all + 1, off + d, yard + y, worst.max(d));
            for (n, r) in same.iter_mut().zip([&have, &by]) { *n += (0..2).filter(|x| best(r)[*x] == best(&want)[*x]).count(); }
            assert!((ours.value() - theirs[0].value()).abs() < 0.05, "{map} position {i} tick {tick}: value {} and {} in `lines`", ours.value(), theirs[0].value());
            // (the turn may be a shot ahead that one of them has not)
            let pair = best(&want);
            if tick > 0 || theirs.iter_mut().any(|l| !l.advance(&pair, &cfg)) || !ours.advance(&pair) { break; }
            kept += 1;
            e.step(&mut s, &pair);
            if s.result.is_some() { break; }
        }
    }
    f.close();
    println!("{map}: {all} searches, {kept} trees went on; {:.1}% of the lines went to other turns than in `lines`, {:.1}% at most, by the yardstick {:.1}%; the same first choice {} times of {}, by the yardstick {}",
        100.0 * off / all as f64, 100.0 * worst, 100.0 * yard / all as f64, same[0], 2 * all, same[1]);
    assert!(kept > 5, "{map}: only {kept} trees went on");
    assert!(off < 1.5 * yard + 0.01 * all as f64);
    assert_eq!(f.used()[0], 0, "some of the store was never given back");
}
#[test]
fn the_same_lines_as_the_live_search_on_columns() { the_same_lines("columns-21"); }
#[test]
fn the_same_lines_as_the_live_search_on_pillars() { the_same_lines("pillars-21"); }
#[test]
fn the_same_lines_as_the_live_search_on_arena() { the_same_lines("arena-21"); }

/// Lines asked for by pairs of the root's turns, for the mixed final move: each pair gets as many as it is to have and no more, and brings what it does in `lines`,
/// as nearly as the yardstick.
fn pairs_get_their_lines(map: &str) {
    let _one = one_at_a_time();
    let (e, net, cfg, lines) = (Engine::shipped(map), net_of(map), config(map), 900);
    let near = nearly(&net);
    let f = forest(&e, &cfg, 8, 256);
    let mind = f.mind(&net).unwrap();
    let (mut n, mut off, mut yard) = (0, 0.0, 0.0);
    for (i, s) in positions(&e, 0..4, 10).into_iter().enumerate() {
        let mut theirs = [live(&e, &net, &cfg), live(&e, &near, &cfg)];
        let lead = Lead { e: &e, cfg: &cfg, root: &s, net: None };
        for l in &mut theirs {
            l.plant(0, &s, &cfg).unwrap();
            assert_eq!(l.run(lines, None, 1, Some(&lead)), Ok(lines));
        }
        let mut ours = Search::new(&e, &mind, i, &net, &cfg, &s);
        ours.run(&s, lines);
        // the six likeliest turns of each against each other, as far as all three trees have them
        let roots = [live_root(&theirs[0]), live_root(&theirs[1]), ours.root()];
        let at = |r: &Root, x: usize, t: &RawTurn| r[x].iter().position(|a| a.0 == *t);
        let top = [0, 1].map(|x| {
            let mut l = roots[0][x].clone();
            l.sort_by_key(|a| std::cmp::Reverse(a.1));
            l.into_iter().map(|a| a.0).filter(|t| roots.iter().all(|r| at(r, x, t).is_some())).take(6).collect::<Vec<_>>()
        });
        let turns: Vec<[RawTurn; 2]> = top[0].iter().flat_map(|a| top[1].iter().map(move |b| [*a, *b])).collect();
        for floor in [50, 400] {
            let cells = |t: &Tree| t.cells().into_iter().map(|c| (c.0, (c.1, c.2))).collect::<std::collections::HashMap<_, _>>();
            let ends: Vec<bool> = turns.iter().map(|t| { let mut s = s; e.step(&mut s, t); s.result.is_some() }).collect();
            let places: Vec<u32> = turns.iter().map(|t| ours.place(t).unwrap()).collect();
            let (was, had) = (cells(&ours.tree), ours.tree.root().0);
            let need: u32 = places.iter().map(|p| floor - was.get(p).map_or(0, |c| c.1).min(floor)).sum();
            assert!(ends.iter().all(|e| !e), "{map} position {i}: a turn ends the game, take another");
            if need > 0 {
                ours.tree.send_pairs(&places, had + need);
                ours.tree.wait();
            }
            assert_eq!(ours.tree.root().0, had + need);
            let now = cells(&ours.tree);
            for l in 0..2 {
                let pairs: Vec<_> = turns.iter().map(|t| (at(&roots[l], 0, &t[0]).unwrap(), at(&roots[l], 1, &t[1]).unwrap())).collect();
                theirs[l].fill_pairs(&pairs, floor, 100_000, None, 1).unwrap();
            }
            for (t, p) in turns.iter().zip(&places) {
                let [a, b] = [0, 1].map(|l| theirs[l].pair(at(&roots[l], 0, &t[0]).unwrap(), at(&roots[l], 1, &t[1]).unwrap()));
                let c = now[p];
                assert_eq!(c.1, floor.max(was.get(p).map_or(0, |c| c.1)), "{map} position {i}, {t:?}");
                (n, off, yard) = (n + 1, off + (a.0 - c.0).abs() as f64, yard + (a.0 - b.0).abs() as f64);
            }
        }
    }
    f.close();
    println!("{map}: {n} pairs of turns are {:.4} off their result in `lines`, by the yardstick {:.4}", off / n as f64, yard / n as f64);
    assert!(n > 300 && off < 2.0 * yard + 0.01 * n as f64);
    assert_eq!(f.used()[0], 0, "some of the store was never given back");
}
#[test]
fn pairs_get_their_lines_on_columns() { pairs_get_their_lines("columns-21"); }
#[test]
fn pairs_get_their_lines_on_pillars() { pairs_get_their_lines("pillars-21"); }
#[test]
fn pairs_get_their_lines_on_arena() { pairs_get_their_lines("arena-21"); }

/// Trees of several networks at once, in the same waves: each search and each reading is, to the last bit, what it is with nothing else under way.
#[test]
fn networks_side_by_side() {
    let _one = one_at_a_time();
    let map = "pillars-21";
    let (e, cfg, lines) = (Engine::shipped(map), PvConfig { lead_at: 0, ..config(map) }, 900);
    let mut rng = Rng::new(11);
    let six: Vec<PvNet> = (0..6).map(|k| {
        let mut n = net_of(map);
        n.w.iter_mut().for_each(|w| *w *= 1.0 + k as f32 * (rng.unit() as f32 - 0.5) / 8.0);
        n.widened()
    }).collect();
    let at = positions(&e, 0..8, 40);
    let f = forest(&e, &cfg, 8, 1024);
    // (with six networks new places are taken, and used again)
    let mut last: Option<Vec<_>> = None;
    for together in [true, false, true] {
        let minds: Vec<_> = six.iter().map(|n| f.mind(n).unwrap()).collect();
        let one = |i: usize| {
            let (s, k) = (&at[i / six.len()], i % six.len());
            let read = minds[k].plot(i).read(&[(*s, 0), (*s, 1)]).unwrap();
            let mut a = Search::new(&e, &minds[k], i, &six[k], &cfg, s);
            a.run(s, lines);
            (a.root(), a.value().to_bits(), read.concat().iter().map(|v| v.to_bits()).collect::<Vec<u32>>())
        };
        let all = six.len() * at.len();
        let start = std::sync::Barrier::new(all);
        let now: Vec<_> = if together {
            std::thread::scope(|t| {
                let on: Vec<_> = (0..all).map(|i| { let (one, start) = (&one, &start); t.spawn(move || { start.wait(); one(i) }) }).collect();
                on.into_iter().map(|h| h.join().unwrap()).collect()
            })
        } else { (0..all).map(one).collect() };
        for (i, a) in now.iter().enumerate() {
            let (p, k) = (i / six.len(), i % six.len());
            if k > 0 { assert!(a.1 != now[i - 1].1 && a.2 != now[i - 1].2, "position {p}: networks {} and {k} say the same", k - 1); }
            if let Some(l) = &last { assert!(*a == l[i], "position {p}, network {k}: another tree beside others than alone"); }
        }
        last = Some(now);
    }
    f.close();
    assert_eq!(f.used()[0], 0, "some of the store was never given back");
}

/// The same position with the two fighters in each other's place.
fn swapped(s: &State) -> State {
    let mut o = *s;
    o.fighters.swap(0, 1);
    let n = s.n_projectiles as usize;
    o.projectiles[..n].iter_mut().for_each(|p| p.owner = 1 - p.owner);
    let n = s.n_areas as usize;
    o.areas[..n].iter_mut().for_each(|a| a.owner = 1 - a.owner);
    if o.since.who < 2 { o.since.who = 1 - o.since.who; }
    o
}
/// Neither fighter is better off for being the first of the two, with lines under way (eight in a tree) or one at a time: with the fighters in each other's place all values
/// are the exact opposite, and every turn gets the same lines. (Without shots ahead: each fighter draws the other's ways by chance, and not the same ones.)
#[test]
fn no_side_is_favored() {
    let _one = one_at_a_time();
    for map in ["arena-21", "columns-21", "pillars-21"] {
        let (e, net, cfg) = (Engine::shipped(map), net_of(map), PvConfig { lead_at: 0, ..config(map) });
        for most in [1, 8] {
            let f = forest(&e, &cfg, most, 256);
            let mind = f.mind(&net).unwrap();
            let (all, mut same, mut off) = (positions(&e, 0..6, 8), 0, 0.0);
            for (i, s) in all.iter().enumerate() {
                let [a, b] = [*s, swapped(s)].map(|s| {
                    let mut l = Search::new(&e, &mind, i, &net, &cfg, &s);
                    l.run(&s, 1500);
                    (l.root(), l.value())
                });
                same += (a.1 == -b.1 && (0..2).all(|x| a.0[x] == b.0[1 - x])) as usize;
                off += (a.1 + b.1) as f64 / 2.0 / all.len() as f64;
            }
            f.close();
            println!("{map}, {most} lines of a tree at a time: {same} of {} searches the exact opposite with the fighters swapped, fighter 0 better off by {off:+.6}", all.len());
            // (two shots of the same tick stand in the order of the fighters, which now and then decides which one of too many is left out)
            assert!(nets().is_some() || same + 1 >= all.len(), "{same} of {}", all.len());
            assert!(off.abs() < 5e-4, "{off}");
        }
    }
}
