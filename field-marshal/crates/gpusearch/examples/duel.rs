//! Two searches against each other in whole games, trees kept from tick to tick, the same network on both sides and both
//! fighters always in sight; this processor stands in for the GPU, so what counts is lines, not time:
//!   duel MAP NET.json PAIRS THREADS FIRST_PAIR SETTING_A SETTING_B
//! SETTING: LINES              one line at a time (`pvsearch::Search::iterate`)
//!          bLINES,UNDER_WAY   in batches as the bot does without `tree_pv_flow`, a line under way counting turn by turn
//!          pLINES,UNDER_WAY   the same with `tree_pv_flight_pairs`
//!          fLINES,WAITING,OUT,ASKED,POSITIONS[,LEAST,C,JOIN,GUESSES,TOGETHER,HEAVY]   `tree_pv_flow`: a batch is back once it was asked after ASKED times (8
//!                             walks each; 60 is the time a batch takes on the M4), a store of POSITIONS
//!          wLINES,WIDTH,POSITIONS[,OTHER,SHARE,ANEW,FIRST,CAP,GROW,PAIR_N,SEQ]   the search in waves of at most WIDTH lines (`WaveHow`), a store of POSITIONS;
//!                             ANEW 1: every move from an empty tree
//! Every start is played twice, seats swapped. A line a game as it ends (GAME, twice its start's number and one more with the seats
//! swapped, A's points, how much more hp A had left), the score at the end.
//! BOTH=1 in the environment: two waves at once (`WaveHow::both`).
//! LEADS=1: both sides have the shots ahead and round corners that the bot has.
//! JUDGE=40000 in the environment: a search of so many lines from an empty tree judges every move. A line a move: MOVE game tick, whose
//! (0 A, 1 B), what the turn gives up by it, whether both could act, hp of the one who moves and of the other, the turn, the judge's.
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use victris_engine::pvnet::{Inputs, Pass, PvNet, CLASSES};
use victris_engine::pvsearch::{pick, Batching, PvConfig, Reader, Rng, Search};
use victris_engine::state::FState;
use victris_engine::{Engine, RawTurn};
use victris_gpusearch::flow::{Flow, FlowHow, Lead, Slow};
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
    let next = AtomicUsize::new(0);
    let got = std::sync::Mutex::new(vec![0f64; pairs]);
    let make = |s: &str| -> One {
        let v: Vec<f32> = s.trim_start_matches(['b', 'p', 'f', 'w']).split(',').map(|v| v.parse().expect("a setting")).collect();
        match &s[..1] {
            "b" => One::Batched(Search::new(&e, &net, cfg), v[0] as u32, Batching { flight: v[1] as usize, least: (v[1] as usize / 4).max(1), loss: 0.0, ..Batching::default() }),
            "p" => One::Batched(Search::new(&e, &net, cfg), v[0] as u32, Batching { flight: v[1] as usize, least: (v[1] as usize / 4).max(1), loss: 0.0, by_pair: true, again: true, cap: 1.0, ..Batching::default() }),
            "f" => {
                let how = FlowHow { most: v[1] as u32, c: v.get(6).copied().unwrap_or(cfg.c), join: v.get(7).copied().unwrap_or(0.0) as u32, kids: v.get(8).copied().unwrap_or(1.0) as u32, together: v.get(9).copied().unwrap_or(1.0) as u32, heavy: v.get(10).copied().unwrap_or(128.0) as u32, ..FlowHow::with_room(v[4] as u32) };
                let mut f = Flow::new(Slow::new(vec![(&wide, Tables::new(&e, leads).unwrap())], &how, 1024, v[3] as usize), &how);
                f.least = v.get(5).copied().unwrap_or(0.0);
                One::Flow(Box::new(f), v[0] as u32, v[2] as usize, false)
            }
            "w" => {
                let how = WaveHow { width: v[1] as u32, other: v.get(3).copied().unwrap_or(1.0) as u32, share: v.get(4).copied().unwrap_or(0.25), first: v.get(6).copied().unwrap_or(32.0) as u32, cap: v.get(7).copied().unwrap_or(1.0), grow: v.get(8).copied().unwrap_or(1.0), pair_n: v.get(9).copied().unwrap_or(64.0) as u32, seq: v.get(10).copied().unwrap_or(4.0) as u32, fill: std::env::var("FILL").map_or(0, |v| v.parse().unwrap()), both: std::env::var("BOTH").is_ok_and(|v| v != "0"), ..WaveHow::with_room(v[2] as u32) };
                One::Waves(Box::new(Waves::new(wave::Slow::new(vec![(&wide, Tables::new(&e, leads).unwrap())], &how), &how)), v[0] as u32, false, v.get(5) == Some(&1.0))
            }
            _ => One::Alone(Search::new(&e, &net, cfg), v[0] as u32),
        }
    };
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| {
                let reader = Here::new(&net);
                let mut judge = judged.map(|lines| {
                    let how = FlowHow { most: 64, walkers: 6, ..FlowHow::with_room(3 * lines) };
                    (Flow::new(Slow::new(vec![(&wide, Tables::new(&e, leads).unwrap())], &how, 64, 1), &how), lines)
                });
                let mut by: Vec<One> = a[5..7].iter().map(|s| make(s)).collect();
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
                            One::Flow(_, _, _, on) | One::Waves(_, _, on, _) => *on = false,
                        }
                    }
                    while s.result.is_none() {
                        let mut pair = [RawTurn::IDLE; 2];
                        if (0..2).any(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle) {
                            for (p, q) in by.iter_mut().enumerate() {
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
                                        f.run(*lines, None, *out, leads.then_some(&Lead { e: &e, cfg: &cfg, root: &s })).unwrap();
                                        *on = true;
                                        f.root()
                                    }
                                    One::Waves(w, lines, on, anew) => {
                                        if !*on {
                                            w.plant(0, &s, &cfg).unwrap();
                                        }
                                        w.aim(&s, &cfg);
                                        w.run(*lines, None, 1, leads.then_some(&Lead { e: &e, cfg: &cfg, root: &s })).unwrap();
                                        *on = true;
                                        let _ = anew;
                                        w.root()
                                    }
                                };
                                // (the first turns are drawn from the lines, so that no two starts are one game)
                                pair[seat] = pick(&root[seat].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), if s.tick < 12 { 1.0 } else { 0.0 }, &mut rng);
                            }
                            if let Some((j, lines)) = &mut judge {
                                j.plant(0, &s, &cfg).unwrap();
                                j.run(*lines, None, 2, None).unwrap();
                                let root = j.root();
                                for seat in 0..2 {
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
                        e.step(&mut s, &pair);
                        for q in &mut by {
                            match q {
                                One::Alone(q, _) | One::Batched(q, _, _) => {
                                    q.advance(&pair[0], &pair[1]);
                                }
                                One::Flow(f, _, _, on) => *on = *on && f.advance(&pair, &cfg),
                                One::Waves(w, _, on, anew) => *on = *on && !*anew && w.advance(&pair, &cfg),
                            }
                        }
                    }
                    let z = victris_engine::pvsearch::outcome(&s).unwrap_or(0.0) as f64;
                    let points = (1.0 + if swap == 0 { z } else { -z }) / 2.0;
                    println!("GAME {} {points} {}", 2 * first + g, (s.fighters[swap].hp - s.fighters[1 - swap].hp).clamp(-100, 100));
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
