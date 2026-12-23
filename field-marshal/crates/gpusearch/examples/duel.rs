//! Two searches against each other in whole games, trees kept from tick to tick, the same network on both sides and both
//! fighters always in sight; this processor stands in for the GPU, so what counts is lines, not time:
//!   duel MAP NET.json PAIRS THREADS FIRST_PAIR SETTING_A SETTING_B
//! SETTING: LINES              one line at a time (`pvsearch::Search::iterate`)
//!          bLINES,UNDER_WAY   in batches as the bot does without `tree_pv_flow`, a line under way counting turn by turn
//!          pLINES,UNDER_WAY   the same with `tree_pv_flight_pairs`
//!          fLINES,WAITING,OUT,ASKED,POSITIONS[,LEAST,C,JOIN,GUESSES,TOGETHER,HEAVY]   `tree_pv_flow`: a batch is back once it was asked after ASKED times (8
//!                             walks each; 60 is the time a batch takes on the M4), a store of POSITIONS
//!          wLINES,WIDTH,POSITIONS[,OTHER,SHARE,ANEW,FIRST,CAP,GROW,PAIR_N,SEQ,FILL]   the search in waves of at most WIDTH lines (`WaveHow`), a store of POSITIONS;
//!                             ANEW 1: every move from an empty tree
//!          tMS,WIDTH,POSITIONS,..   the same, but a move is over after MS as if time passed: COST=0.31,0.0262 in the environment is what
//!                             a wave costs, and each of its lines
//!          jMS,..,FILL,RATE,PART,LESS,SLOWER,SLICES,WAITING[,TOGETHER,HEAVY]   both together (`joint`), the first numbers as for `t`: the core picks RATE lines a millisecond
//!                             (one that is for the waves costs it LESS as much) and gets PART of all lines, up to WAITING at once; a wave costs
//!                             SLOWER times as much, because the GPU does the core's positions too; they tell each other SLICES times a move
//! Every start is played twice, seats swapped. A line a game as it ends (GAME, twice its start's number and one more with the seats
//! swapped, A's points, how much more hp A had left, and for searches in waves the new lines, waves and dropped lines a move), the score at the end.
//! BOTH=1 in the environment: two waves at once (`WaveHow::both`).
//! LEADS=1: both sides have the shots ahead and round corners that the bot has.
//! More settings after B do not play, but keep a tree of the same game; with JUDGE, a line for every search, position and fighter:
//! WOULD game tick setting's-number fighter what-its-choice-gives-up same-as-the-judge's (1/0) share-of-the-judge's-lines-there turn judge's-turn value-by-it value-by-the-judge what-a-turn-drawn-from-its-lines-gives-up its-lines
//! SHARP=0.012: PLACE start tick value-by-the-judge value-by-A the-turns-so-far, where the two are so far apart: PLACES reads them.
//! PLACES=FILE: no games. Every setting looks at each of these places with a new tree: WAY place setting's-number value judge's A's.
//! For searches in waves also DROPPED place setting's-number lines-without-room of new-lines. DEEP=TURN, a turn as in TOPS: DEEP, the positions
//! from it on down the pairs with most lines, or down the pairs DOWN=7.0,0.3,.. (places in the lists of fighter 0 and 1).
//! ROOTS=1 with PLACES: TOPS place setting's-number fighter, and its seven turns with most lines, each with them and its mean result.
//! READ=1: READ game tick setting's-number fighter part-of-its-lines-at-what-the-first-setting-chooses-for-the-other
//! part-of-the-first-setting's-lines-at-what-it-chooses-itself the-same-choice (1/0).
//! LOOK=1: LOOK game tick setting's-number fighter its-value its-lines turn-with-most-lines that-one's-part, then the parts of its lines that
//! stand still, step, dash, and that use attack 0, 1, 2.. (what a search leans to shows in their averages, long before it does in games).
//! TRIED=1: and where their choices differ, what the judge gives the position after each of them against the turn that was really played by the
//! other side: TRIED game tick setting's-number fighter value turn (SAME game tick fighter where all choose the same). TRIED=2: only these lines.
//! FROM=100: no judge before this tick.
//! UNTIL=12: games stop at this tick (for the lines above, the score means nothing then).
//! JUDGE=40000 in the environment: a search of so many lines from an empty tree judges every move. A line a move: MOVE game tick, whose
//! (0 A, 1 B), what the turn gives up by it, whether both could act, hp of the one who moves and of the other, the turn, the judge's.
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use victris_engine::pvnet::{Inputs, Pass, PvNet, CLASSES};
use victris_engine::pvsearch::{pick, Batching, PvConfig, Reader, Rng, Search};
use victris_engine::state::FState;
use victris_engine::turn::{AttackIn, DirIn};
use victris_engine::{Engine, RawTurn};
use victris_gpusearch::flow::{Flow, FlowHow, Lead, Slow};
use victris_gpusearch::joint::{Joint, JointHow};
use victris_gpusearch::wave::{self, WaveHow, Waves};
use victris_gpusearch::Tables;

type Cell<T> = std::cell::UnsafeCell<T>;
/// Reads the batches of `pvsearch::Search` on this processor, at once.
struct Here<'a> {
    net: &'a PvNet,
    x: Vec<Cell<Vec<Inputs>>>,
    o: Vec<Cell<Vec<[f32; 1 + CLASSES]>>>,
}
unsafe impl Sync for Here<'_> {}
const ROOM: usize = 256;
impl<'a> Here<'a> {
    fn new(net: &'a PvNet) -> Here<'a> {
        Here { net, x: (0..8).map(|_| Cell::new((0..2 * ROOM).map(|_| Inputs::default()).collect())).collect(), o: (0..8).map(|_| Cell::new(vec![[0.0; 1 + CLASSES]; 2 * ROOM])).collect() }
    }
}
impl Reader for Here<'_> {
    fn slots(&self) -> usize {
        self.x.len()
    }
    fn room(&self) -> usize {
        ROOM
    }
    fn put(&self, k: usize, v: usize, x: &Inputs) {
        let to = unsafe { &mut (&mut *self.x[k].get())[v] };
        (to.n, to.n0, to.n1) = (x.n, x.n0, x.n1);
        to.idx[..x.n].copy_from_slice(&x.idx[..x.n]);
        to.val[..x.n].copy_from_slice(&x.val[..x.n]);
    }
    fn go(&self, k: usize, views: usize) {
        let mut p = Pass::default();
        let (x, o) = unsafe { (&*self.x[k].get(), &mut *self.o[k].get()) };
        for v in 0..views {
            self.net.forward(&x[v], &mut p);
            o[v][0] = p.g;
            o[v][1..].copy_from_slice(&p.logits);
        }
    }
    fn done(&self, _: usize) -> bool {
        true
    }
    fn failed(&self) -> bool {
        false
    }
    fn out(&self, k: usize, v: usize, to: &mut [f32; 1 + CLASSES]) {
        *to = unsafe { (&*self.o[k].get())[v] }
    }
}

enum One<'a> {
    Alone(Search<'a>, u32),
    Batched(Search<'a>, u32, Batching<'static>),
    /// (.. whether its tree is of the game as it stands)
    Flow(Box<Flow<Slow<'a>>>, u32, usize, bool),
    Waves(Box<Waves<wave::Slow<'a>>>, u32, bool, bool),
    /// (.. slices, rate, less)
    Joint(Box<Joint<Slow<'a>, wave::Slow<'a>>>, u32, f64, bool),
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| a[i].parse::<usize>().expect("a number");
    let (e, net) = (Engine::shipped(&a[0]), PvNet::load(std::path::Path::new(&a[1])).expect("the map's network"));
    let (pairs, threads, first) = (n(2), n(3), n(4));
    let wide = net.widened();
    // (LEADS=1: with the shots ahead and round corners that the bot has)
    let leads = std::env::var("LEADS").is_ok_and(|v| v != "0");
    let cfg = if leads { PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() } } else { PvConfig::default() };
    let judged: Option<u32> = std::env::var("JUDGE").ok().map(|v| v.parse().expect("a number"));
    let by_all = a.len() > 7;
    let sharp: Option<f64> = std::env::var("SHARP").ok().map(|v| v.parse().expect("a value"));
    let tops = std::env::var("ROOTS").is_ok_and(|v| v != "0");
    let look = std::env::var("LOOK").is_ok_and(|v| v != "0");
    let read = std::env::var("READ").is_ok();
    let tried = std::env::var("TRIED").is_ok_and(|v| v != "0");
    let only = std::env::var("TRIED").is_ok_and(|v| v == "2");
    let from = std::env::var("FROM").map_or(0, |v| v.parse().expect("a tick"));
    let until = std::env::var("UNTIL").map_or(i32::MAX, |v| v.parse().expect("a tick"));
    let next = AtomicUsize::new(0);
    let got = std::sync::Mutex::new(vec![0f64; pairs]);
    let cost: Vec<f64> = std::env::var("COST").unwrap_or("0.31,0.0262".into()).split(',').map(|v| v.parse().expect("a number")).collect();
    let make = |s: &str| -> One {
        let v: Vec<f32> = s.trim_start_matches(['b', 'p', 'f', 'w', 't', 'j']).split(',').map(|v| v.parse().expect("a setting")).collect();
        match &s[..1] {
            "b" => One::Batched(Search::new(&e, &net, cfg), v[0] as u32, Batching { flight: v[1] as usize, least: (v[1] as usize / 4).max(1), loss: 0.0, ..Batching::default() }),
            "p" => One::Batched(Search::new(&e, &net, cfg), v[0] as u32, Batching { flight: v[1] as usize, least: (v[1] as usize / 4).max(1), loss: 0.0, by_pair: true, again: true, cap: 1.0, ..Batching::default() }),
            "f" => {
                let how = FlowHow { most: v[1] as u32, c: v.get(6).copied().unwrap_or(cfg.c), join: v.get(7).copied().unwrap_or(0.0) as u32, kids: v.get(8).copied().unwrap_or(1.0) as u32, together: v.get(9).copied().unwrap_or(1.0) as u32, heavy: v.get(10).copied().unwrap_or(128.0) as u32, ..FlowHow::with_room(v[4] as u32) };
                let mut f = Flow::new(Slow::new(vec![(&wide, Tables::new(&e, leads).unwrap())], &how, 1024, v[3] as usize), &how);
                f.least = v.get(5).copied().unwrap_or(0.0);
                One::Flow(Box::new(f), v[0] as u32, v[2] as usize, false)
            }
            "w" | "t" | "j" => {
                let how = WaveHow { width: v[1] as u32, other: v.get(3).copied().unwrap_or(1.0) as u32, share: v.get(4).copied().unwrap_or(0.25), first: v.get(6).copied().unwrap_or(32.0) as u32, cap: v.get(7).copied().unwrap_or(1.0), grow: v.get(8).copied().unwrap_or(1.0), pair_n: v.get(9).copied().unwrap_or(64.0) as u32, seq: v.get(10).copied().unwrap_or(4.0) as u32, fill: v.get(11).copied().unwrap_or(0.0) as u32, both: std::env::var("BOTH").is_ok_and(|v| v != "0"), ..WaveHow::with_room(v[2] as u32) };
                let mut w = Waves::new(wave::Slow::new(vec![(&wide, Tables::new(&e, leads).unwrap())], &how), &how);
                if s.starts_with('t') { w.toll = Some([cost[0], cost[1], v[0] as f64, 0.0]); }
                if s.starts_with('j') {
                    w.toll = Some([cost[0] * v[15] as f64, cost[1] * v[15] as f64, v[0] as f64, 0.0]);
                    let how = FlowHow { most: v[17] as u32, together: v.get(18).copied().unwrap_or(1.0) as u32, heavy: v.get(19).copied().unwrap_or(128.0) as u32, kids: 0, ..FlowHow::with_room((v[2] as u32).max(200_000)) };
                    let f = Flow::new(Slow::new(vec![(&wide, Tables::new(&e, leads).unwrap())], &how, 1024, 8), &how);
                    return One::Joint(Box::new(Joint::new(f, w, JointHow { core: v[13] as f64, less: v[14] as f64, ..JointHow::default() })), v[16] as u32, v[12] as f64, false);
                }
                One::Waves(Box::new(w), if s.starts_with('t') { u32::MAX } else { v[0] as u32 }, false, v.get(5) == Some(&1.0))
            }
            _ => One::Alone(Search::new(&e, &net, cfg), v[0] as u32),
        }
    };
    if let Ok(file) = std::env::var("PLACES") {
        let text = std::fs::read_to_string(file).expect("the places");
        let places: Vec<Vec<&str>> = text.lines().filter(|l| l.starts_with("PLACE")).map(|l| l.split_whitespace().collect()).collect();
        let next = AtomicUsize::new(0);
        std::thread::scope(|sc| {
            for _ in 0..threads {
                sc.spawn(|| {
                    let mut by: Vec<One> = a[5..].iter().map(|s| make(s)).collect();
                    let reader = Here::new(&net);
                    loop {
                        let i = next.fetch_add(1, SeqCst);
                        let Some(v) = places.get(i) else { break };
                        let mut s = e.new_match(9000 + v[1].parse::<i64>().unwrap());
                        for t in &v[5..] {
                            let (x, y) = t.split_once(',').unwrap();
                            e.step(&mut s, &[x, y].map(|t| RawTurn::unpack(t.parse().unwrap())));
                        }
                        assert_eq!(s.tick.to_string(), v[2]);
                        for (p, q) in by.iter_mut().enumerate() {
                            let lead = leads.then_some(Lead { e: &e, cfg: &cfg, root: &s, net: None });
                            let r = match q {
                                One::Alone(q, lines) => { q.clear(); q.iterate(&s, *lines); q.root() }
                                One::Batched(q, lines, how) => { q.clear(); q.iterate_batched(&s, *lines, 1, None, &reader, Batching { ..*how }); q.root() }
                                One::Joint(j, slices, rate, _) => {
                                    j.plant_by(0, &s, &cfg, None).unwrap();
                                    j.waves.toll.as_mut().unwrap()[3] = 0.0;
                                    j.join(0, &s, &cfg, None).unwrap();
                                    j.as_if(*slices, [*rate, 2.0 * *rate], 2, lead.as_ref()).unwrap();
                                    j.waves.adds_up().unwrap();
                                    let (t, d) = (j.waves.told(), j.did);
                                    println!("DROPPED {i} {p} {} of {} in {} waves, deepest {}", t.capped, t.lines - t.lent + d.core, t.waves, t.deep);
                                    println!("JOINT {i} {p} core {} abroad {} waves {} root {} gave {} back {} shared {} moved {}", d.core, d.abroad, t.lines - t.lent, j.waves.visits(), d.gave, d.back, d.shared, d.moved);
                                    j.waves.root()
                                }
                                One::Flow(f, lines, out, _) => { f.plant(0, &s, &cfg).unwrap(); f.run(*lines, None, *out, lead.as_ref()).unwrap(); f.root() }
                                One::Waves(w, lines, _, _) => {
                                    w.plant(0, &s, &cfg).unwrap();
                                    if let Some(t) = &mut w.toll { t[3] = 0.0; }
                                    let was = w.told();
                                    let new = w.run(*lines, None, 1, lead.as_ref()).unwrap();
                                    let is = w.told();
                                    if let Some(turn) = std::env::var("DEEP").ok().and_then(|v| v.parse::<u32>().ok()) {
                                        // down the pairs with most lines, from fighter 0's turn `turn` at the root
                                        let mut id = w.at_root();
                                        let first: Vec<Option<u32>> = w.root()[0].iter().map(|t| t.0.pack()).collect();
                                        let (nodes, acts, _) = w.sea.tree();
                                        let way: Vec<(u32, u32)> = std::env::var("DOWN").map_or(vec![], |v| v.split(',').map(|p| { let (a, b) = p.split_once('.').unwrap(); (a.parse().unwrap(), b.parse().unwrap()) }).collect());
                                        for depth in 0..9 {
                                            let d = nodes[id as usize];
                                            println!("DEEP {p} {depth}: {} lines, worth {:.3}, the network {:.3}", d.n, (d.w + d.v) / (d.n + 1) as f32, d.v);
                                            if d.len == 0 { break; }
                                            for f in 0..2 {
                                                let l = &acts[d.at[f] as usize * 8..][..(if f == 0 { d.len & 0xffff } else { d.len >> 16 }) as usize];
                                                let mut o: Vec<usize> = (0..l.len()).collect();
                                                o.sort_by_key(|k| std::cmp::Reverse(l[*k].n));
                                                println!("     {f}: {}", o.iter().take(6).map(|k| format!("#{k} {}:{:.3} p{:.2}", l[*k].n, l[*k].w / l[*k].n.max(1) as f32, l[*k].prior)).collect::<Vec<_>>().join("  "));
                                            }
                                            let mut best = (0, 0);
                                            for (k, c) in nodes.iter().enumerate() {
                                                if c.parent != id || k as u32 == id { continue; }
                                                if depth == 0 && first[(c.pair >> 16) as usize] != Some(turn) { continue; }
                                                if let Some(p) = way.get(depth) { if c.pair != p.0 << 16 | p.1 { continue; } best = (c.n, k as u32); break; }
                                                if c.n > best.0 { best = (c.n, k as u32); }
                                            }
                                            if best.1 == 0 { break; }
                                            println!("     goes on with pair {} {}", nodes[best.1 as usize].pair >> 16, nodes[best.1 as usize].pair & 0xffff);
                                            id = best.1;
                                        }
                                    }
                                    println!("DROPPED {i} {p} {} of {new} in {} waves, deepest {}", is.capped - was.capped, is.waves - was.waves, is.deep);
                                    w.root()
                                }
                            };
                            let mean = r[0].iter().map(|t| t.1 as f64 * t.2 as f64).sum::<f64>() / r[0].iter().map(|t| t.1 as f64).sum::<f64>().max(1.0);
                            println!("WAY {i} {p} {mean:.4} {} {}", v[3], v[4]);
                            if tops {
                                for f in 0..2 {
                                    let mut l = r[f].clone();
                                    l.sort_by_key(|t| std::cmp::Reverse(t.1));
                                    println!("TOPS {i} {p} {f} {}", l.iter().take(7).map(|t| format!("{}:{}:{:.3}", t.0.pack().unwrap_or(0), t.1, t.2)).collect::<Vec<_>>().join(" "));
                                }
                            }
                        }
                    }
                });
            }
        });
        return;
    }
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| {
                let reader = Here::new(&net);
                let mut judge = judged.map(|lines| {
                    let how = FlowHow { most: 64, walkers: 6, ..FlowHow::with_room(3 * lines) };
                    (Flow::new(Slow::new(vec![(&wide, Tables::new(&e, leads).unwrap())], &how, 64, 1), &how), lines)
                });
                let mut by: Vec<One> = a[5..].iter().map(|s| make(s)).collect();
                loop {
                    let g = next.fetch_add(1, SeqCst);
                    if g >= 2 * pairs {
                        break;
                    }
                    let (k, swap) = (g / 2, g % 2);
                    let (mut s, mut rng) = (e.new_match(9000 + (first + k) as i64), Rng::new(177 + (first + k) as u64));
                    for q in &mut by {
                        match q {
                            One::Alone(q, _) | One::Batched(q, _, _) => q.clear(),
                            One::Flow(_, _, _, on) | One::Waves(_, _, on, _) | One::Joint(_, _, _, on) => *on = false,
                        }
                    }
                    let mut did = [[0u64; 4]; 2];
                    let mut played: Vec<[u32; 2]> = Vec::new();
                    while s.result.is_none() && s.tick < until {
                        let mut pair = [RawTurn::IDLE; 2];
                        if (0..2).any(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle) {
                            let mut roots: Vec<[Vec<(RawTurn, u32, f32)>; 2]> = Vec::new();
                            for (p, q) in by.iter_mut().enumerate() {
                                // (who only looks on needs its tree from a few ticks before the judge's first)
                                if p > 1 && s.tick < from - 8 { continue; }
                                let seat = p ^ swap;
                                let root = match q {
                                    One::Alone(q, lines) => {
                                        q.iterate(&s, *lines);
                                        q.root()
                                    }
                                    One::Batched(q, lines, how) => {
                                        q.iterate_batched(&s, *lines, 1, None, &reader, Batching { ..*how });
                                        q.root()
                                    }
                                    One::Flow(f, lines, out, on) => {
                                        if !*on {
                                            f.plant(0, &s, &cfg).unwrap();
                                        }
                                        f.aim(&s, &cfg);
                                        f.run(*lines, None, *out, leads.then_some(&Lead { e: &e, cfg: &cfg, root: &s, net: None })).unwrap();
                                        *on = true;
                                        f.root()
                                    }
                                    One::Joint(j, slices, rate, on) => {
                                        if !*on { j.plant_by(0, &s, &cfg, None).unwrap(); }
                                        j.waves.aim(&s, &cfg);
                                        j.waves.toll.as_mut().unwrap()[3] = 0.0;
                                        let (was, had) = (j.waves.told(), j.waves.visits());
                                        j.join(0, &s, &cfg, None).unwrap();
                                        j.as_if(*slices, [*rate, 2.0 * *rate], 2, leads.then_some(&Lead { e: &e, cfg: &cfg, root: &s, net: None })).unwrap();
                                        let is = j.waves.told();
                                        for (t, x) in did[p.min(1)].iter_mut().zip([1, j.waves.visits() - had, is.waves - was.waves, is.capped - was.capped]) { *t += x as u64; }
                                        *on = true;
                                        j.waves.root()
                                    }
                                    One::Waves(w, lines, on, anew) => {
                                        if !*on {
                                            w.plant(0, &s, &cfg).unwrap();
                                        }
                                        w.aim(&s, &cfg);
                                        if let Some(t) = &mut w.toll { t[3] = 0.0; }
                                        let was = w.told();
                                        let new = w.run(*lines, None, 1, leads.then_some(&Lead { e: &e, cfg: &cfg, root: &s, net: None })).unwrap();
                                        let is = w.told();
                                        for (t, x) in did[p.min(1)].iter_mut().zip([1, new, is.waves - was.waves, is.capped - was.capped]) { *t += x as u64; }
                                        if *lines < u32::MAX && new < *lines / 10 * 9 { println!("FEW {} {} {new} on top of {}, {:?}", 2 * first + g, s.tick, w.visits() - new, w.told()); }
                                        *on = true;
                                        let _ = anew;
                                        w.root()
                                    }
                                };
                                if judged.is_some() || read { roots.push(root.clone()); }
                                if look {
                                    for f in 0..2 {
                                        if root[f].len() < 2 { continue; }
                                        let all = root[f].iter().map(|t| t.1 as f64).sum::<f64>().max(1.0);
                                        let mean = root[f].iter().map(|t| t.1 as f64 * t.2 as f64).sum::<f64>() / all;
                                        let top = root[f].iter().max_by_key(|t| t.1).unwrap();
                                        let mut part = [0f64; 11];
                                        for t in &root[f] {
                                            let way = if t.0.dash != DirIn::None { 2 } else if t.0.mv != DirIn::None { 1 } else { 0 };
                                            part[way] += t.1 as f64 / all;
                                            if let AttackIn::Named { attack, .. } = t.0.attack { part[3 + (attack as usize).min(7)] += t.1 as f64 / all; }
                                        }
                                        println!("LOOK {} {} {p} {f} {mean:.5} {all} {} {:.4} {}", 2 * first + g, s.tick, top.0.pack().unwrap_or(0), top.1 as f64 / all, part.map(|v| format!("{v:.4}")).join(" "));
                                    }
                                }
                                if p > 1 { continue; }
                                // (the first turns are drawn from the lines, so that no two starts are one game)
                                pair[seat] = pick(&root[seat].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), if s.tick < 12 { 1.0 } else { 0.0 }, &mut rng);
                            }
                            if read && (0..2).all(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle) {
                                let part = |l: &[(RawTurn, u32, f32)], t: &RawTurn| l.iter().filter(|u| u.0 == *t).map(|u| u.1 as f64).sum::<f64>() / l.iter().map(|u| u.1 as f64).sum::<f64>().max(1.0);
                                let top = |l: &[(RawTurn, u32, f32)]| pick(&l.iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 0.0, &mut Rng::new(1));
                                let tops: Vec<[RawTurn; 2]> = roots.iter().map(|r| [top(&r[0]), top(&r[1])]).collect();
                                for p in 1..roots.len() {
                                    for seat in 0..2 {
                                        println!("READ {} {} {p} {seat} {:.4} {:.4} {}", 2 * first + g, s.tick, part(&roots[p][1 - seat], &tops[0][1 - seat]), part(&roots[0][seat], &tops[p][seat]), (tops[p][seat] == tops[0][seat]) as u8);
                                    }
                                }
                            }
                            if let Some((j, lines)) = judge.as_mut().filter(|_| s.tick >= from) {
                                let root = if only { Default::default() } else {
                                    j.plant(0, &s, &cfg).unwrap();
                                    j.run(*lines, None, 2, leads.then_some(&Lead { e: &e, cfg: &cfg, root: &s, net: None })).unwrap();
                                    j.root()
                                };
                                if tried {
                                    for seat in 0..2 {
                                        let turns: Vec<RawTurn> = roots.iter().map(|r| pick(&r[seat].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), 0.0, &mut rng)).collect();
                                        if turns.iter().all(|t| *t == turns[0]) { println!("SAME {} {} {seat}", 2 * first + g, s.tick); continue; }
                                        let mut known: Vec<(RawTurn, f64)> = Vec::new();
                                        for (p, turn) in turns.iter().enumerate() {
                                            let v = match known.iter().find(|k| k.0 == *turn) {
                                                Some(k) => k.1,
                                                None => {
                                                    let mut t = s.clone();
                                                    let mut both = pair;
                                                    both[seat] = *turn;
                                                    e.step(&mut t, &both);
                                                    let v = match &t.result {
                                                        Some(r) => match r.winner { Some(w) if w as usize == seat => 1.0, Some(_) => -1.0, None => 0.0 },
                                                        None => {
                                                            j.plant(0, &t, &cfg).unwrap();
                                                            j.run(*lines, None, 2, leads.then_some(&Lead { e: &e, cfg: &cfg, root: &t, net: None })).unwrap();
                                                            let r = j.root();
                                                            r[seat].iter().map(|t| t.1 as f64 * t.2 as f64).sum::<f64>() / r[seat].iter().map(|t| t.1 as f64).sum::<f64>().max(1.0)
                                                        }
                                                    };
                                                    known.push((*turn, v));
                                                    v
                                                }
                                            };
                                            println!("TRIED {} {} {p} {seat} {v:.4} {:?}", 2 * first + g, s.tick, turn.pack().unwrap_or(0));
                                        }
                                    }
                                }
                                if let Some(least) = sharp {
                                    let mean = |l: &[(RawTurn, u32, f32)]| l.iter().map(|t| t.1 as f64 * t.2 as f64).sum::<f64>() / l.iter().map(|t| t.1 as f64).sum::<f64>().max(1.0);
                                    let (deep, flat) = (mean(&root[0]), mean(&roots[0][0]));
                                    if (deep - flat).abs() >= least {
                                        println!("PLACE {} {} {deep:.4} {flat:.4} {}", first + k, s.tick, played.iter().map(|t| format!("{},{}", t[0], t[1])).collect::<Vec<_>>().join(" "));
                                    }
                                                                    }
                                let worth = |l: &[(RawTurn, u32, f32)]| l.iter().map(|t| t.1 as f64 * t.2 as f64).sum::<f64>() / l.iter().map(|t| t.1 as f64).sum::<f64>().max(1.0);
                                for (p, r) in roots.iter().enumerate().filter(|_| by_all) {
                                    for seat in 0..2 {
                                        let all: u32 = root[seat].iter().map(|t| t.1).sum();
                                        if root[seat].len() < 2 { continue; }
                                        let well: Vec<_> = root[seat].iter().filter(|t| t.1 * 500 >= all).collect();
                                        let (best, least) = well.iter().fold((-9f32, 9f32), |(b, l), t| (b.max(t.2), l.min(t.2)));
                                        let turn = r[seat].iter().max_by_key(|t| t.1).unwrap().0;
                                        let there = root[seat].iter().find(|t| t.0 == turn);
                                        let own = well.iter().max_by_key(|t| t.1).unwrap();
                                        let mix = r[seat].iter().map(|t| t.1 as f64 * (best - well.iter().find(|w| w.0 == t.0).map_or(least, |w| w.2)) as f64).sum::<f64>() / r[seat].iter().map(|t| t.1 as f64).sum::<f64>().max(1.0);
                                        println!("WOULD {} {} {p} {seat} {:.4} {} {:.4} {:?} {:?} {:.4} {:.4} {mix:.4} {}", 2 * first + g, s.tick, best - well.iter().find(|t| t.0 == turn).map_or(least, |t| t.2), (own.0 == turn) as u8, there.map_or(0.0, |t| t.1 as f64 / all as f64), turn.pack().unwrap(), own.0.pack().unwrap(), worth(&r[seat]), worth(&root[seat]), r[seat].iter().map(|t| t.1).sum::<u32>());
                                    }
                                }
                                for seat in (0..2).filter(|_| !by_all) {
                                    let all: u32 = root[seat].iter().map(|t| t.1).sum();
                                    let well: Vec<_> = root[seat].iter().filter(|t| t.1 * 500 >= all).collect();
                                    if well.len() < 2 { continue; }
                                    let (best, least) = well.iter().fold((-9f32, 9f32), |(b, l), t| (b.max(t.2), l.min(t.2)));
                                    let got = well.iter().find(|t| t.0 == pair[seat]).map_or(least, |t| t.2);
                                    let own = well.iter().max_by_key(|t| t.1).unwrap();
                                    let both = (0..2).all(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle);
                                    println!("MOVE {} {} {} {:.4} {} {} {} {:?} {:?}", 2 * first + g, s.tick, seat ^ swap, best - got, both as u8, s.fighters[seat].hp, s.fighters[1 - seat].hp, pair[seat].pack().unwrap(), own.0.pack().unwrap());
                                }
                            }
                        }
                        played.push(pair.map(|t| t.pack().unwrap_or(0)));
                        let old = s;
                        e.step(&mut s, &pair);
                        for q in &mut by {
                            match q {
                                One::Alone(q, _) | One::Batched(q, _, _) => {
                                    q.advance(&pair[0], &pair[1]);
                                }
                                One::Flow(f, _, _, on) => *on = *on && f.advance(&pair, &cfg),
                                One::Joint(j, _, _, on) => *on = *on && j.advance(&pair, &old, &s, &cfg),
                                One::Waves(w, _, on, anew) => *on = *on && !*anew && w.advance(&pair, &cfg),
                            }
                        }
                    }
                    let z = victris_engine::pvsearch::outcome(&s).unwrap_or(0.0) as f64;
                    let points = (1.0 + if swap == 0 { z } else { -z }) / 2.0;
                    let each: String = did.iter().filter(|d| d[0] > 0).map(|d| format!(" {} lines {} waves {} dropped", d[1] / d[0], d[2] / d[0], d[3] / d[0])).collect();
                    println!("GAME {} {points} {} ticks {}{each}", 2 * first + g, (s.fighters[swap].hp - s.fighters[1 - swap].hp).clamp(-100, 100), s.tick);
                    got.lock().unwrap()[k] += points / 2.0;
                }
            });
        }
    });
    let v = got.lock().unwrap();
    let c = v.len() as f64;
    let m = v.iter().sum::<f64>() / c;
    let sd = (v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (c - 1.0).max(1.0)).sqrt();
    println!("{} v {} on {}: {} games, A scored {:.1}% +- {:.1}", a[5], a[6], a[0], 2 * v.len(), 100.0 * m, 196.0 * sd / c.sqrt());
}
