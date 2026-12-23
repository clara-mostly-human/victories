//! Whole games between two searches on any computer, by counted lines and not by the clock. Both keep their trees from tick to tick, both fighters always in sight:
//!   asif MAP NET.json PAIRS FIRST_PAIR A B [FILE for the games, whole when they are all played]
//! A and B: `c` today's search, `b60000` lines a move (`b0`: as many as the other one just did), W250 `Flow::weighing` from 250 lines on, V256 again every so many, R1 `Flow::rounded_to_nearest`, `o1` one line after another;
//! `j150` the search on the whole chip, as if it had 150 ms of an M1 Max a move (`Joint::as_if`), with a1100 the core's picks a ms beside waves, z20 its exchanges, D0:
//! without `direct`, M1: with `weighs`, W250 for the core's half; `w16384` the waves alone, `b` lines; `p130000f45000` two whole trees (`twin`), so many lines of the waves (up to 2,000: ms,
//! as with `j`) and of the core, which tell each other what they know T24 times a move (T0: only at its end), at the positions with Y40 of 10,000 lines.
//! TOLL=0.446,0.000115: what a wave costs in ms and each of its new lines. ROOM=1500000,900000: positions there is room for, the waves' and the core's.
//! Every start is played twice, seats swapped. A line a game: GAME, its number, A's points, how much more hp A had left, ticks, lines a move of both, and the seconds
//! it took. The score at the end.
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{outcome, pick, PvConfig, Rng};
use victris_engine::state::{FState, State};
use victris_engine::{Engine, RawTurn};
use victris_gpusearch::flow::{self, Flow, FlowHow, Lead};
use victris_gpusearch::joint::{Joint, JointHow};
use victris_gpusearch::{tops::TopsHow, twin::Twin};
use victris_gpusearch::wave::{self, WaveHow, Waves};
use victris_gpusearch::Tables;

enum Side<'a> {
    Joint(Box<Joint<flow::Slow<'a>, wave::Slow<'a>>>),
    Today(Box<Flow<flow::Slow<'a>>>),
    Waves(Box<Waves<wave::Slow<'a>>>),
    Twin(Box<Twin<flow::Slow<'a>, wave::Slow<'a>>>),
}

/// The number after letter `c` in a way, or `or`.
fn set(way: &str, c: char, or: u32) -> u32 {
    way.split_once(c).map_or(or, |(_, v)| v.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().expect("a number in the way"))
}
/// What the halves of a `p` way tell each other: `T` times in a search (24; 0: nothing), the positions with `Y` of 10,000 lines (40).
fn tops(w: &str) -> Option<TopsHow> {
    let times = set(w, 'T', 24) as u32;
    (times > 0).then(|| TopsHow { times, part: set(w, 'Y', 40) as f32 * 1e-4, ..TopsHow::default() })
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| a[i].parse::<usize>().expect("a number");
    let (e, net) = (Engine::shipped(&a[0]), PvNet::load(std::path::Path::new(&a[1])).expect("the map's network").widened());
    let (pairs, first, ways) = (n(2), n(3), [a[4].as_str(), a[5].as_str()]);
    let list = |name: &str, or: &str| std::env::var(name).unwrap_or(or.into()).split(',').map(|v| v.parse::<f64>().expect("a number")).collect::<Vec<_>>();
    let (toll, room) = (list("TOLL", "0.446,0.000115"), list("ROOM", "1500000,900000"));
    let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
    let tables = || vec![(&net, Tables::new(&e, true).unwrap())];
    let mut by = ways.map(|w| {
        if w.starts_with('w') {
            let how = WaveHow { width: set(w, 'w', 16384), ..WaveHow::with_room(room[0] as u32) };
            return Side::Waves(Box::new(Waves::new(wave::Slow::new(tables(), &how), &how)));
        }
        let joint = w.starts_with('j');
        let alone = set(w, 'o', 0) != 0;
        let one = FlowHow { most: if alone { 1 } else { 2048 }, walkers: if alone { 1 } else { 6 }, together: if alone { 1 } else { set(w, 't', if joint { 8 } else { 1 }) }, own: if joint { victris_gpusearch::joint::OWN } else { 0 }, ..FlowHow::with_room(room[1] as u32) };
        let mut f = Flow::new(flow::Slow::new(tables(), &one, if alone { 1 } else { 1024 }, if alone { 0 } else { 2 }), &one);
        f.weighing(set(w, 'W', 0));
        f.weighing_every(set(w, 'V', 256));
        if set(w, 'R', 0) != 0 { f.rounded_to_nearest(); }
        if !joint && !w.starts_with('p') { return Side::Today(Box::new(f)); }
        let how = WaveHow::with_room(room[0] as u32);
        if w.starts_with('p') { return Side::Twin(Box::new(Twin::new(f, Waves::new(wave::Slow::new(tables(), &how), &how), 2, tops(w)))); }
        Side::Joint(Box::new(Joint::new(f, Waves::new(wave::Slow::new(tables(), &how), &how), JointHow { direct: set(w, 'D', 1) != 0, weighs: set(w, 'M', 0) != 0, ..JointHow::default() })))
    });
    // (a side that does as many lines as the other one thinks after it)
    let order = if ways[0].contains("b0") { [1, 0] } else { [0, 1] };
    let (mut got, mut all) = (Vec::new(), String::new());
    for k in first..first + pairs {
        let mut both = 0.0;
        for swap in 0..2 {
            let begun = std::time::Instant::now();
            let (mut s, mut rng) = (e.new_match(9000 + k as i64), Rng::new(177 + k as u64));
            let (mut before, mut moves, mut lines): (Option<State>, u32, [f64; 2]) = (None, 0, [0.0; 2]);
            // how much less a side's most tried turn is worth, as it sees it itself, than the best with a hundredth of its lines; and how often .01 and more
            let mut less = [(0f64, 0u32); 2];
            while s.result.is_none() {
                let lead = Lead { e: &e, cfg: &cfg, root: &s, net: None };
                for side in &mut by {
                    match side {
                        Side::Joint(j) => if before.is_some_and(|o| j.advance_to(&e, &o, &s, &cfg)) { j.aim(&s, &cfg) } else { j.plant_by(0, &s, &cfg, None).unwrap() },
                        Side::Today(f) => if before.is_some_and(|o| f.advance_to(&e, &o, &s, &cfg)) { f.aim(&s, &cfg) } else { f.plant(0, &s, &cfg).unwrap() },
                        Side::Twin(f) => if before.is_some_and(|o| f.advance_to(&e, &o, &s, &cfg)) { f.aim(&s, &cfg) } else { f.plant_by(0, &s, &cfg, None).unwrap() },
                        Side::Waves(f) => if before.is_some_and(|o| f.advance_to(&e, &o, &s, &cfg)) { f.aim(&s, &cfg) } else { f.plant(0, &s, &cfg).unwrap() },
                    }
                }
                let mut pair = [RawTurn::IDLE; 2];
                if (0..2).any(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle) {
                    moves += 1;
                    let (mut last, mut roots) = (0, [vec![], vec![]]);
                    for p in order {
                        let (w, seat) = (ways[p], p ^ swap);
                        let less = &mut less[p];
                        let mut list = |l: &[Vec<(RawTurn, u32, f32)>; 2]| {
                            let all: u32 = l[seat].iter().map(|t| t.1).sum();
                            let most = l[seat].iter().max_by_key(|t| t.1).map_or(0.0, |t| t.2);
                            let by = l[seat].iter().filter(|t| t.1 as f64 >= 0.01 * all as f64 && t.1 > 0).fold(most, |m, t| m.max(t.2)) - most;
                            *less = (less.0 + by as f64, less.1 + (by >= 0.01) as u32);
                            l[seat].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>()
                        };
                        (last, roots[p]) = match &mut by[p] {
                            Side::Joint(j) => {
                                j.waves.toll = Some([toll[0], toll[1], set(w, 'j', 150) as f64, 0.0]);
                                j.join(0, &s, &cfg, None).unwrap();
                                let had = j.visits();
                                j.as_if(set(w, 'z', 20), [set(w, 'a', 1100) as f64, 2000.0], 2, Some(&lead)).unwrap();
                                j.waves.toll = None;
                                (j.visits().saturating_sub(had), list(&j.root()))
                            }
                            Side::Twin(t) => {
                                // (up to 2,000 it is a time, else so many lines)
                                let much = set(w, 'p', 150);
                                if much <= 2000 { t.waves.toll = Some([toll[0], toll[1], much as f64, 0.0]); }
                                let did = t.run_each([if much <= 2000 { u32::MAX } else { much }, set(w, 'f', 100_000)], None, 1, &lead).unwrap();
                                t.waves.toll = None;
                                (did, list(&t.root()))
                            }
                            Side::Today(f) => {
                                let many = match set(w, 'b', 60_000) { 0 => last, v => v };
                                (f.run(many, None, 2, Some(&lead)).unwrap(), list(&f.root()))
                            }
                            Side::Waves(f) => {
                                let many = match set(w, 'b', 60_000) { 0 => last, v => v };
                                (f.run(many, None, 2, Some(&lead)).unwrap(), list(&f.root()))
                            }
                        };
                        lines[p] += last as f64;
                    }
                    // (as `play` draws them)
                    for p in 0..2 { pair[p ^ swap] = pick(&roots[p], if s.tick < 12 { 1.0 } else { 0.0 }, &mut rng); }
                }
                before = Some(s);
                e.step(&mut s, &pair);
            }
            let z = outcome(&s).unwrap_or(0.0) as f64;
            let points = (1.0 + if swap == 0 { z } else { -z }) / 2.0;
            let line = format!("GAME {} {points} {} ticks {} lines {:.0} {:.0}, chose worse by {:.5} {:.5}, by .01 and more {} {} times, {:.0} s", 2 * k + swap, (s.fighters[swap].hp - s.fighters[1 - swap].hp).clamp(-100, 100), s.tick, lines[0] / moves.max(1) as f64, lines[1] / moves.max(1) as f64, less[0].0 / moves.max(1) as f64, less[1].0 / moves.max(1) as f64, less[0].1, less[1].1, begun.elapsed().as_secs_f64());
            println!("{line}");
            all += &format!("{} v {} on {}: {line}\n", ways[0], ways[1], a[0]);
            both += points / 2.0;
        }
        got.push(both);
    }
    if let Some(f) = a.get(6) { std::fs::write(f, all).expect("the file for the games"); }
    let c = got.len() as f64;
    let m = got.iter().sum::<f64>() / c;
    let sd = (got.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (c - 1.0).max(1.0)).sqrt();
    println!("{} v {} on {}: {} games, A scored {:.1}% +- {:.1}", ways[0], ways[1], a[0], 2 * got.len(), 100.0 * m, 196.0 * sd / c.sqrt());
}
