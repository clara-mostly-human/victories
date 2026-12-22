//! Two searches against each other in whole games on the GPU of a Mac, each with the same time a move, the same network, and the chip
//! to itself while it thinks. Both keep their trees from tick to tick, and both fighters are always in sight:
//!   play MAP NET.json PAIRS FIRST_PAIR MS A B
//! A and B: `wWIDTH` the search in waves (`ocean`), waves of so many lines at most; `w8192k2` two waves in a hand-over;
//!          else a way of `speed`, such as 2t8h128w2048n512.
//! PLAY_ROOM=waves,flow in the environment: positions there is room for in the store of each (3000000,1200000).
//! Every start is played twice, seats swapped. The first turns are drawn from the lines, so that no two starts are one game.
//! A line a game as it ends (GAME, twice its start's number and one more with the seats swapped, A's points, how much more hp A had
//! left, ticks, lines a move of A and of B, the latest move of each in ms), the score at the end.

#[cfg(not(target_os = "macos"))]
fn main() { println!("this needs the GPU of a Mac"); }

#[cfg(target_os = "macos")]
fn main() {
    use std::time::{Duration, Instant};
    use victris_engine::pvnet::PvNet;
    use victris_engine::pvsearch::{outcome, pick, PvConfig, Rng};
    use victris_engine::state::FState;
    use victris_engine::{Engine, RawTurn, State};
    use victris_gpusearch::flow::{open, Chip, Flow, FlowHow, Lead};
    use victris_gpusearch::ocean::Ocean;
    use victris_gpusearch::wave::{WaveHow, Waves};
    use victris_gpusearch::Tables;

    enum Side<'a> {
        Waves(Box<Waves<Ocean>>),
        Flow(Box<Flow<Box<dyn Chip + Send + 'a>>>, usize),
    }
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| a[i].parse::<usize>().expect("a number");
    let (e, net) = (Engine::shipped(&a[0]), PvNet::load(std::path::Path::new(&a[1])).expect("the map's network").widened());
    let (pairs, first, think) = (n(2), n(3), Duration::from_millis(n(4) as u64));
    let rooms: Vec<u32> = std::env::var("PLAY_ROOM").unwrap_or("3000000,1200000".into()).split(',').map(|v| v.parse().expect("a number")).collect();
    let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
    static NEVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    // (a way: a number, then letters with a number each, as `speed` reads them)
    let set = |w: &str, c: char, or: u32| w.split_once(c).map_or(or, |(_, v)| v.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().expect("a number in a way"));
    let mut by: Vec<Side> = a[5..].iter().map(|w| match w.strip_prefix('w') {
        Some(_) => {
            let how = WaveHow { width: set(w, 'w', 8192), several: set(w, 'k', 1), ..WaveHow::with_room(rooms[0]) };
            Side::Waves(Box::new(Waves::new(Ocean::open(vec![(&net, Tables::new(&e, true).unwrap())], &how).expect("the GPU"), &how)))
        }
        None => {
            let how = FlowHow { most: set(w, 'w', 1024), known: set(w, 'n', 0) * 1024, ..FlowHow::with_room(rooms[1]) };
            let chip = open(vec![(&net, Tables::new(&e, true).unwrap())], &how, if how.most > 2048 { 2048 } else { 1024 }, false, &NEVER).expect("the GPU");
            let mut f = Flow::new(chip, &how);
            f.ahead_of(set(w, 'k', 1));
            f.under_way(how.most);
            f.together(set(w, 't', 1), set(w, 'h', 128));
            f.chip.look_up(how.known > 0);
            let out = w.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().expect("batches out");
            Side::Flow(Box::new(f), out)
        }
    }).collect();
    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0); }
    // The most tried turns of both fighters after `think` at `s`, the lines and how many ms late; the tree goes on from `old` if it can.
    let ask = |by: &mut Side, old: Option<&State>, s: &State, think: Duration| -> ([Vec<(RawTurn, u32)>; 2], u32, f64) {
        let begun = Instant::now();
        let (until, lead) = (Some(begun + think), Lead { e: &e, cfg: &cfg, root: s });
        let (root, lines) = match by {
            Side::Waves(w) => {
                if old.is_some_and(|o| w.advance_to(&e, o, s, &cfg)) { w.aim(s, &cfg) } else { w.plant(0, s, &cfg).unwrap() }
                let lines = w.run(u32::MAX, until, 2, Some(&lead)).expect("the GPU answers");
                (w.root().map(|l| l.iter().map(|t| (t.0, t.1)).collect()), lines)
            }
            Side::Flow(f, out) => {
                if old.is_some_and(|o| f.advance_to(&e, o, s, &cfg)) { f.aim(s, &cfg) } else { f.plant(0, s, &cfg).unwrap() }
                let lines = f.run(u32::MAX, until, *out, Some(&lead)).expect("the GPU answers");
                (f.root().map(|l| l.iter().map(|t| (t.0, t.1)).collect()), lines)
            }
        };
        (root, lines, (begun.elapsed().as_secs_f64() - think.as_secs_f64()) * 1e3)
    };
    // PLAY_LOOK=20:2000: no games, but what both choose at so many positions of one, with a new tree and with one kept from the tick
    // before, held against B's choice after so many ms: how much of the lines of each fighter goes to other turns, and the value.
    if let Some((ticks, long)) = std::env::var("PLAY_LOOK").ok().and_then(|v| v.split_once(':').map(|(a, b)| (a.parse::<usize>().unwrap(), b.parse::<u64>().unwrap()))) {
        let game = victris_gpusearch::game::game(&e, &net, cfg, 4 * ticks);
        let off = |r: &[Vec<(RawTurn, u32)>; 2], q: &[Vec<(RawTurn, u32)>; 2]| [0, 1].map(|x| {
            let sum = |l: &Vec<(RawTurn, u32)>| l.iter().map(|t| t.1 as f64).sum::<f64>().max(1.0);
            let (a, b) = (sum(&r[x]), sum(&q[x]));
            0.5 * (r[x].iter().map(|t| (t.1 as f64 / a - q[x].iter().filter(|u| u.0 == t.0).map(|u| u.1 as f64).sum::<f64>() / b).abs()).sum::<f64>()
                + q[x].iter().filter(|u| !r[x].iter().any(|t| t.0 == u.0)).map(|u| u.1 as f64 / b).sum::<f64>())
        });
        let value = |by: &mut Side| match by { Side::Waves(w) => w.value(), Side::Flow(f, _) => f.value() };
        // (PLAY_LOOK=20:2000 with a third search named after B: it is the judge, and both trees are kept through the whole game)
        if by.len() > 2 {
            let long_game = victris_gpusearch::game::game(&e, &net, cfg, 8 * ticks);
            let (mut all, mut old, mut told) = ([[0f64; 4]; 2], None, 0.0);
            for k in 0..8 * ticks {
                let now = &long_game[k].0;
                let judged = k % 8 == 7;
                let mut line = String::new();
                let truth = if judged { let r = ask(&mut by[2], None, now, Duration::from_millis(long)).0; line = format!("{k}: value {:.3};", value(&mut by[2])); told += 1.0; Some((r, value(&mut by[2]))) } else { None };
                for p in 0..2 {
                    let (root, l, _) = ask(&mut by[p], old.as_ref(), now, think);
                    let Some((t, v)) = &truth else { continue };
                    let (d, w) = (off(t, &root), value(&mut by[p]));
                    // what the turn it would play gets of the judge's lines, against the judge's own
                    let miss = [0, 1].map(|x| { let sum: f64 = t[x].iter().map(|u| u.1 as f64).sum(); let own = root[x].iter().max_by_key(|u| u.1).unwrap().0; (t[x].iter().map(|u| u.1).max().unwrap() as f64 - t[x].iter().filter(|u| u.0 == own).map(|u| u.1 as f64).sum::<f64>()) / sum });
                    line += &format!("  {} {l} lines, off {:.2} {:.2}, choice worse by {:.2} {:.2}, value {w:.3};", ["A", "B"][p], d[0], d[1], miss[0], miss[1]);
                    for (s, x) in all[p].iter_mut().zip([(d[0] + d[1]) / 2.0, (w - v).abs() as f64, l as f64, (miss[0] + miss[1]) / 2.0]) { *s += x; }
                }
                if judged { println!("{line}"); }
                old = Some(*now);
            }
            for (i, a) in all.iter().enumerate() { println!("{} kept: {:.3} of the lines elsewhere, value off by {:.3}, {:.0} lines, choices worse by {:.3}", ["A", "B"][i], a[0] / told, a[1] / told, a[2] / told, a[3] / told); }
            return;
        }
        let mut all = [[0f64; 3]; 4];
        for k in 0..ticks {
            let (old, now) = (&game[4 * k].0, &game[4 * k + 1].0);
            let (truth, _, _) = ask(&mut by[1], None, now, Duration::from_millis(long));
            let v = value(&mut by[1]);
            let mut line = format!("{k}: value {v:.3};");
            for (p, q) in by.iter_mut().enumerate() {
                for kept in 0..2 {
                    if kept == 1 { ask(q, None, old, think); }
                    let (root, l, _) = ask(q, if kept == 1 { Some(old) } else { None }, now, think);
                    let (d, w) = (off(&truth, &root), value(q));
                    line += &format!("  {}{} {l} lines, off {:.2} {:.2}, value {w:.3};", ["A", "B"][p], [" new", " kept"][kept], d[0], d[1]);
                    for (s, v) in all[2 * p + kept].iter_mut().zip([(d[0] + d[1]) / 2.0, (w - v).abs() as f64, l as f64]) { *s += v / ticks as f64; }
                }
            }
            println!("{line}");
        }
        for (i, a) in all.iter().enumerate() { println!("{}: {:.3} of the lines elsewhere, value off by {:.3}, {:.0} lines", ["A new", "A kept", "B new", "B kept"][i], a[0], a[1], a[2]); }
        return;
    }
    let mut got = Vec::new();
    for k in first..first + pairs {
        let mut both = 0.0;
        for swap in 0..2 {
            let (mut s, mut rng) = (e.new_match(9000 + k as i64), Rng::new(177 + k as u64));
            let (mut before, mut moves, mut lines, mut late): (Option<State>, u32, [f64; 2], [f64; 2]) = (None, 0, [0.0; 2], [0.0; 2]);
            while s.result.is_none() {
                let mut pair = [RawTurn::IDLE; 2];
                if (0..2).any(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle) {
                    moves += 1;
                    for (p, q) in by.iter_mut().enumerate() {
                        let seat = p ^ swap;
                        let (root, l, ms) = ask(q, before.as_ref(), &s, think);
                        (lines[p], late[p]) = (lines[p] + l as f64, late[p].max(ms));
                        pair[seat] = pick(&root[seat], if s.tick < 12 { 1.0 } else { 0.0 }, &mut rng);
                    }
                } else {
                    // (nobody can do anything this tick: the trees go along)
                    for q in &mut by { ask(q, before.as_ref(), &s, Duration::ZERO); }
                }
                before = Some(s);
                e.step(&mut s, &pair);
            }
            let z = outcome(&s).unwrap_or(0.0) as f64;
            let points = (1.0 + if swap == 0 { z } else { -z }) / 2.0;
            let each = lines.map(|l| l / moves.max(1) as f64);
            println!("GAME {} {points} {} ticks {} lines {:.0} {:.0} late {:.1} {:.1}", 2 * k + swap, (s.fighters[swap].hp - s.fighters[1 - swap].hp).clamp(-100, 100), s.tick, each[0], each[1], late[0], late[1]);
            both += points / 2.0;
        }
        got.push(both);
    }
    let c = got.len() as f64;
    let m = got.iter().sum::<f64>() / c;
    let sd = (got.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (c - 1.0).max(1.0)).sqrt();
    println!("{} v {} on {}, {} ms a move: {} games, A scored {:.1}% +- {:.1}", a[5], a[6], a[0], think.as_millis(), 2 * got.len(), 100.0 * m, 196.0 * sd / c.sqrt());
}
