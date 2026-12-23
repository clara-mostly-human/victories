//! plan LIST DIR SETUPS [--ticks N] [--every K] [--show N] [--of NAME] [--rows OUT] [--net N --search LINES]: the searcher's proposals and the
//! strategy's ranking of them on real turns.
//!
//! LIST has a game a line: id, date, the two bots' names with | between them. Prints --show turns of each plan (of the
//! bot --of, else of either) with the ranked list and the move that was played, and the time the two layers take. With
//! --rows every sampled turn goes to OUT as f32: `ROWS`.

use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Instant;
use victris_engine::plan::{rank, Plan, Ranked, TERMS};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{PvConfig, Search};
use victris_engine::proposals::Searcher;
use victris_engine::replay::parse_replay;
use victris_engine::setupbook::Book;
use victris_engine::state::{State, NO_BUFF};
use victris_engine::events::Event;
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::GOS;
use victris_engine::stayout::go_of;
use victris_engine::Engine;

/// game, seat, tick, plan, hp lead before, after 5, 10, 20 and 40 turns, the result (1 won, -1 lost, 0), the network's
/// value, the seat's bot and the other's by their place in OUT.names, how many moves there were; then of the worth in all,
/// of the start of a setup, of each term, and of what a search of --search lines makes of it: what the move played has, the middle over all moves, the least and the most.
const ROWS: usize = 14 + 4 * (3 + TERMS);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |n: &str| args.iter().position(|a| a == n).map(|i| args[i + 1].clone());
    let number = |n: &str, or: usize| opt(n).map_or(or, |v| v.parse().unwrap());
    let (ticks, every, show) = (number("--ticks", 3), number("--every", 50), number("--show", 1));
    let e = Engine::shipped("columns-21");
    let (book, refused) = Book::read(&e, &std::fs::read_to_string(&args[2]).unwrap());
    eprintln!("{} setups, {} refused {:?}", book.lines, refused.len(), refused.first());
    let t = Instant::now();
    let searcher = Searcher::new(&e, Box::leak(Box::new(book)), ticks);
    eprintln!("ready in {:.1} s", t.elapsed().as_secs_f64());
    let net = opt("--net").map(|p| PvNet::load(std::path::Path::new(&p)).expect("a network"));
    let list = std::fs::read_to_string(&args[0]).unwrap();
    let games: Vec<Vec<&str>> = list.lines().map(|l| l.split('\t').collect()).collect();
    let mut names: Vec<&str> = Vec::new();
    for n in games.iter().flat_map(|g| g[2].split('|')) {
        if !names.contains(&n) {
            names.push(n);
        }
    }
    let rows = opt("--rows").map(|o| {
        std::fs::write(format!("{o}.names"), names.join("\n")).unwrap();
        Mutex::new(std::io::BufWriter::new(std::fs::File::create(o).unwrap()))
    });
    let races = opt("--races").map(|o| Mutex::new(std::io::BufWriter::new(std::fs::File::create(o).unwrap())));
    let (times, shown, next) = (Mutex::new(Vec::new()), Mutex::new(HashMap::<&str, usize>::new()), AtomicUsize::new(0));
    let (of, lines) = (opt("--of"), number("--search", 0));
    std::thread::scope(|sc| {
        for _ in 0..number("--threads", 4) {
            sc.spawn(|| loop {
                let Some(g) = games.get(next.fetch_add(1, Relaxed)) else { return };
                let who: Vec<&str> = g[2].split('|').collect();
                let Some(r) = std::fs::read_to_string(format!("{}/{}.jsonl", args[1], g[0])).ok().and_then(|t| parse_replay(&t).ok()).filter(|r| r.engine.rules.hash == e.rules.hash) else { continue };
                let mut states: Vec<State> = vec![r.engine.new_match(r.seed)];
                let (mut taken, mut events): (Vec<Vec<(usize, usize)>>, Vec<Event>) = (Vec::new(), Vec::new());
                for t in &r.ticks {
                    let mut s = *states.last().unwrap();
                    if s.result.is_some() {
                        break;
                    }
                    e.step_events(&mut s, &t.turns, &mut events);
                    taken.push(events.iter().filter_map(|v| if let Event::Pickup { fighter, pad, .. } = v { Some((*pad as usize - 1, *fighter as usize - 1)) } else { None }).collect());
                    states.push(s);
                }
                let last = states.len() - 1;
                let winner = states[last].result.as_ref().and_then(|w| w.winner);
                let mut had = [false; 2];
                let mut out: Vec<f32> = Vec::new();
                for k in 0..last {
                    let s = &states[k];
                    (0..2).for_each(|i| had[i] |= s.fighters[i].power_until != NO_BUFF);
                    for x in 0..2 {
                        if (k + 3 * x + g[0].len()) % every != 0 || of.as_ref().is_some_and(|n| n != who[x]) {
                            continue;
                        }
                        if let Some(out) = &races {
                            // stand, turns until the fill, turns each side takes, who had it first within 60 turns of the fill,
                            // game, turn, hp lead now and 30 and 60 turns after the fill, the result
                            let mut line = String::new();
                            for (pad, d) in e.map.pads.iter().enumerate() {
                                let (f, Some(stand)) = (searcher.facts, searcher.facts.pad(s, x, pad)) else { continue };
                                let left = Facts::pad_clock(s, pad);
                                let turns = [x, 1 - x].map(|i| f.at(s, i).map_or(99, |at| f.turns_to(at, d.pos)));
                                let first = (k..last.min(k + left + 60)).find_map(|j| taken[j].iter().find(|t| t.0 == pad).map(|t| if t.1 == x { 1 } else { -1 })).unwrap_or(0);
                                let lead = |k: usize| states[k.min(last)].fighters[x].hp - states[k.min(last)].fighters[1 - x].hp;
                                let won = winner.map_or(0, |w| if w as usize == x + 1 { 1 } else { -1 });
                                line += &format!("{} {left} {} {} {first} {:?} {} {} {} {} {} {won}\n", stand as u8, turns[0], turns[1], d.kind, g[0], k, lead(k), lead(k + left + 30), lead(k + left + 60));
                            }
                            out.lock().unwrap().write_all(line.as_bytes()).unwrap();
                            continue;
                        }
                        let t0 = Instant::now();
                        let Some(list) = searcher.propose(&e, s, x) else { continue };
                        let plan = Plan::of(&e, s, x, had);
                        let ranked = rank(&e, s, x, &plan.weights(), &list);
                        times.lock().unwrap().push(t0.elapsed().as_secs_f64() * 1e3);
                        let played = go_of(&r.ticks[k].turns[x]);
                        let Some(mine) = ranked.iter().find(|r| r.proposal.go == played) else { continue };
                        let best = &ranked[0];
                        let all = |r: &Ranked| r.worth + r.start;
                        if rows.is_none() {
                            let mut shown = shown.lock().unwrap();
                            let n = shown.entry(plan.name()).or_default();
                            let spread = all(best) - all(ranked.last().unwrap());
                            if *n < show && spread > 6.0 && k > 10 {
                                *n += 1;
                                let f = [x, 1 - x].map(|i| &s.fighters[i]);
                                println!("\n{} | {} v {} tick {k} | {} hp at {:?} v {} hp at {:?}", plan.name(), who[x], who[1 - x], f[0].hp, f[0].pos, f[1].hp, f[1].pos);
                                for r in ranked.iter().take(4) {
                                    println!("  {:+6.1}  {}{}", all(r), r.proposal, if r.proposal.go == played { "   <- played" } else { "" });
                                }
                                if !ranked[..4.min(ranked.len())].iter().any(|r| r.proposal.go == played) {
                                    println!("  {:+6.1}  {}   <- played", all(mine), mine.proposal);
                                }
                            }
                        }
                        if rows.is_some() {
                            let lead = |k: usize| (states[k.min(last)].fighters[x].hp - states[k.min(last)].fighters[1 - x].hp) as f32;
                            let v = net.as_ref().map_or(0.0, |n| n.eval(&e, s).v0) * if x == 0 { 1.0 } else { -1.0 };
                            let place = |n: &str| names.iter().position(|m| *m == n).unwrap() as f32;
                            out.extend([next.load(Relaxed) as f32, x as f32, k as f32, plan as u8 as f32, lead(k), lead(k + 5), lead(k + 10), lead(k + 20), lead(k + 40)]);
                            out.extend([winner.map_or(0.0, |w| if w as usize == x + 1 { 1.0 } else { -1.0 }), v, place(who[x]), place(who[1 - x]), ranked.len() as f32]);
                            let mut four = |f: &dyn Fn(&Ranked) -> f32| {
                                let of = || ranked.iter().map(f);
                                out.extend([f(mine), of().sum::<f32>() / ranked.len() as f32, of().fold(f32::MAX, f32::min), of().fold(f32::MIN, f32::max)]);
                            };
                            four(&all);
                            four(&|r| r.start);
                            (0..TERMS).for_each(|t| four(&|r| r.terms[t]));
                            // by move, what its most looked at turn is worth
                            let mut made = [(0, 0.0); GOS];
                            if let (Some(net), true) = (&net, lines > 0) {
                                let mut search = Search::new(&e, net, PvConfig { even_root: 0.5, max_nodes: 100_000, ..Default::default() });
                                search.iterate(s, lines as u32);
                                for (turn, n, q) in &search.root()[x] {
                                    let to = &mut made[go_of(turn)];
                                    if *n > to.0 {
                                        *to = (*n, *q);
                                    }
                                }
                            }
                            four(&|r| made[r.proposal.go].1);
                        }
                    }
                }
                if let Some(rows) = &rows {
                    let bytes: Vec<u8> = out.iter().flat_map(|x| x.to_le_bytes()).collect();
                    rows.lock().unwrap().write_all(&bytes).unwrap();
                }
            });
        }
    });
    let mut times = times.into_inner().unwrap();
    if times.is_empty() {
        return;
    }
    times.sort_by(f64::total_cmp);
    let at = |q: f64| times[(q * (times.len() - 1) as f64) as usize];
    println!("\n{} turns, both layers, ms: middle {:.2}, 90% {:.2}, 99% {:.2}, most {:.2}", times.len(), at(0.5), at(0.9), at(0.99), at(1.0));
}


