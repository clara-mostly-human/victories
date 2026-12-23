//! Two searches against each other in whole games on the GPU of a Mac, each with the same time a move, the same network, and the chip
//! to itself while it thinks. Both keep their trees from tick to tick, and both fighters are always in sight:
//!   play MAP NET.json PAIRS FIRST_PAIR MS A B
//! A and B: `wWIDTH` the search in waves (`ocean`), waves of so many lines at most; `w8192k2` two waves in a hand-over, `f1`: `WaveHow::fill`, `s25`: `share` 0.25, `c10`: `cap` 1.0, `g10`: `grow` 1.0, `v33`: `bold` 3.3, `K32`: `soon` 32, `E5`: `sink` 0.005, `b1`: two at once (`WaveHow::both`);
//!          `jWIDTH` the core and the waves together (`joint`), with `s`, `c`, `g`, `v`, `f` for its waves, and `z30`: `JointHow::slices` 30, `x5`: `step` 0.05, `r2`: `grain`
//!          0.02, `q90`: `core` 0.9, `o3`: three waves out, `n512`: boards kept for the core's half, in thousands, `t8`: up to
//!          eight of its lines go down as one (`FlowHow::together`), `w4096`: so many of them under way at once, `u110`: `JointHow::pays` 1.1 (`u0`: the waves always go, `u9999`: they are never called), `l15`: `ends` 1.5 million, `e4`: the
//!          Neural Engine runs the network for the core's half, four batches out (its models are in the folder PLAY_MODELS), and `T5` beside it: five threads on
//!          other cores make those batches, so that the GPU has the waves alone (`cores`; `H2`: slow cores only, `H1`: a fast one that nobody else wants);
//!          `D0`: not `JointHow::direct`, `M1`: `weighs`, `W250`: `Flow::weighing` from 250 lines on in the core's half;
//!          `pWIDTH` the same two halves, each with its whole tree (`twin`), the letters of `j` but for those of `JointHow`, and `z24`: they add up what they know near
//!          the root 24 times a move (`z0`: only at its end), `Y40`: at the positions with 40 of 10,000 lines;
//!          else a way of `speed`, such as 2t8h128w2048n512, and `W250` there too. `@450` behind either: so many ms a move for that one; `@250000l`: so many
//!          new lines a move, however long they take.
//! PLAY_ROOM=waves,flow in the environment: positions there is room for in the store of each (3000000,1200000).
//! PLAY_MOVES=1: a line for every move of a search in waves: STORE game tick, new lines on top of the kept ones, positions in the store
//! (and with lists) and its room, how often it was moved together in this move and how many ms that took, waves, dropped lines, ms late.
//! PLAY_TURNS=1: a line TURN for every move, with the first turns of both sides, their lines and what each is worth (below).
//! Every start is played twice, seats swapped. The first turns are drawn from the lines, so that no two starts are one game.
//! LOST: the GPU gave no answer in time; the move was thought over again.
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
    use victris_gpusearch::flow::{open, open_beside, Chip, Flow, FlowHow, Lead};
    use victris_gpusearch::joint::{Joint, JointHow};
    use victris_gpusearch::ocean::Ocean;
    use victris_gpusearch::tops::TopsHow;
    use victris_gpusearch::twin::Twin;
    use victris_gpusearch::wave::{Sea, WaveHow, Waves};
    use victris_gpusearch::{cores, rank, Tables};

    enum Side<'a> {
        Waves(Box<Waves<Ocean>>),
        Flow(Box<Flow<Box<dyn Chip + Send + 'a>>>, usize),
        Joint(Box<Joint<Box<dyn Chip + Send + 'a>, Ocean>>, usize),
        Twin(Box<Twin<Box<dyn Chip + Send + 'a>, Ocean>>, usize),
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
    let times: Vec<Duration> = a[5..].iter().map(|w| w.split_once('@').map_or(think, |(_, v)| if v.ends_with('l') { Duration::from_secs(5) } else { Duration::from_millis(v.parse().expect("ms")) })).collect();
    let most: Vec<u32> = a[5..].iter().map(|w| w.split_once('@').and_then(|(_, v)| v.strip_suffix('l')).map_or(u32::MAX, |v| v.parse().expect("lines"))).collect();
    let waves = |w: &str, letter: char| {
            let d = WaveHow::with_room(rooms[0]);
            let part = |c: char, of: f32, or: f32| set(w, c, (or * of).round() as u32) as f32 / of;
            let how = WaveHow { width: set(w, letter, 16384), several: set(w, 'k', 1), fill: set(w, 'f', 2), both: set(w, 'b', 0) != 0, share: part('s', 100.0, d.share), cap: part('c', 10.0, d.cap), grow: part('g', 10.0, d.grow), bold: part('v', 10.0, d.bold), soon: set(w, 'K', d.soon), sink: part('E', 1000.0, d.sink), ..d };
            Waves::new(Ocean::open(vec![(&net, Tables::new(&e, true).unwrap())], &how).expect("the GPU"), &how)
    };
    let mut by: Vec<Side> = a[5..].iter().map(|w| w.split('@').next().unwrap()).map(|w| match w.chars().next() {
        Some('w') => Side::Waves(Box::new(waves(w, 'w'))),
        Some(kind @ ('j' | 'p')) => {
            let how = FlowHow { most: set(w, 'w', 2048), together: set(w, 't', 1), known: set(w, 'n', 512) * 1024, own: if kind == 'j' { victris_gpusearch::joint::OWN } else { 0 }, ..FlowHow::with_room(rooms[1]) };
            let (parts, nine) = (vec![(&net, Tables::new(&e, true).unwrap())], set(w, 'e', 0) as usize);
            let size = how.most.clamp(2048, 4096) as usize / 2;
            let models = std::env::var("PLAY_MODELS").unwrap_or_default();
            let chip = if nine > 0 && set(w, 'T', 0) > 0 {
                cores::open(parts, &how, models.as_ref(), set(w, 'T', 0) as usize, set(w, 'H', 0) as rank::Leaves, &NEVER).map(|c| Box::new(c) as Box<dyn Chip + Send>)
            } else if nine > 0 { open_beside(parts, &how, size, models.as_ref(), &NEVER) } else { open(parts, &how, size, false, &NEVER) };
            let mut f = Flow::new(chip.expect("the GPU"), &how);
            f.chip.look_up(how.known > 0);
            f.weighing(set(w, 'W', 0));
            if kind == 'p' {
                f.under_way(how.most);
                f.together(set(w, 't', 1), set(w, 'h', 128));
                let d = TopsHow::default();
                let how = TopsHow { times: set(w, 'z', d.times), part: set(w, 'Y', (d.part * 1e4) as u32) as f32 * 1e-4, ..d };
                return Side::Twin(Box::new(Twin::new(f, waves(w, 'p'), if nine > 0 { nine } else { 2 }, (how.times > 0).then_some(how))), set(w, 'o', 2) as usize);
            }
            let d = JointHow::default();
            let d = JointHow { out: if nine > 0 { nine } else { d.out }, ..d };
            let how = JointHow { slices: set(w, 'z', d.slices), grain: set(w, 'r', (d.grain * 100.0) as u32) as f64 / 100.0, core: set(w, 'q', (d.core * 100.0) as u32) as f64 / 100.0, step: set(w, 'x', (d.step * 100.0).round() as u32) as f64 / 100.0, direct: set(w, 'D', 1) != 0, weighs: set(w, 'M', 0) != 0, pays: match set(w, 'u', (d.pays * 100.0) as u32) { 9999 => f64::INFINITY, v => v as f64 / 100.0 }, ends: set(w, 'l', (d.ends / 1e5) as u32) as f64 * 1e5, keeps: set(w, 'y', 1) != 0, patient: set(w, 'N', d.patient), guess: set(w, 'G', d.guess), ..d };
            Side::Joint(Box::new(Joint::new(f, waves(w, 'j'), how)), set(w, 'o', 2) as usize)
        }
        _ => {
            let how = FlowHow { most: set(w, 'w', 1024), known: set(w, 'n', 0) * 1024, ..FlowHow::with_room(rooms[1]) };
            let chip = open(vec![(&net, Tables::new(&e, true).unwrap())], &how, if how.most > 2048 { 2048 } else { 1024 }, false, &NEVER).expect("the GPU");
            let mut f = Flow::new(chip, &how);
            f.ahead_of(set(w, 'k', 1));
            f.under_way(how.most);
            f.together(set(w, 't', 1), set(w, 'h', 128));
            f.weighing(set(w, 'W', 0));
            f.chip.look_up(how.known > 0);
            let out = w.split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().expect("batches out");
            Side::Flow(Box::new(f), out)
        }
    }).collect();
    unsafe { libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INTERACTIVE, 0); }
    // The most tried turns of both fighters after `think` at `s`, the lines and how many ms late; the tree goes on from `old` if it can.
    let once = |by: &mut Side, old: Option<&State>, s: &State, begun: Instant, think: Duration, most: u32| -> Result<([Vec<(RawTurn, u32)>; 2], u32), String> {
        let (until, lead) = (Some(begun + think), Lead { e: &e, cfg: &cfg, root: s, net: None });
        let lost = |_| "the GPU gave no answer".to_string();
        Ok(match by {
            Side::Waves(w) => {
                if old.is_some_and(|o| w.advance_to(&e, o, s, &cfg)) { w.aim(s, &cfg) } else { w.plant(0, s, &cfg).map_err(|why| format!("{why:?}"))? }
                let lines = w.run(most, until, 2, Some(&lead)).map_err(lost)?;
                (w.root().map(|l| l.iter().map(|t| (t.0, t.1)).collect()), lines)
            }
            Side::Joint(j, out) => {
                if old.is_some_and(|o| j.advance_to(&e, o, s, &cfg)) { j.aim(s, &cfg) } else { j.plant_by(0, s, &cfg, None).map_err(|why| format!("{why:?}"))? }
                let lines = j.run(most, until, *out, &lead).map_err(lost)?;
                (j.root().map(|l| l.iter().map(|t| (t.0, t.1)).collect()), lines)
            }
            Side::Twin(j, out) => {
                if old.is_some_and(|o| j.advance_to(&e, o, s, &cfg)) { j.aim(s, &cfg) } else { j.plant_by(0, s, &cfg, None).map_err(|why| format!("{why:?}"))? }
                let lines = j.run(most, until, *out, &lead).map_err(lost)?;
                (j.root().map(|l| l.iter().map(|t| (t.0, t.1)).collect()), lines)
            }
            Side::Flow(f, out) => {
                if old.is_some_and(|o| f.advance_to(&e, o, s, &cfg)) { f.aim(s, &cfg) } else { f.plant(0, s, &cfg).map_err(|why| format!("{why:?}"))? }
                let lines = f.run(most, until, *out, Some(&lead)).map_err(lost)?;
                (f.root().map(|l| l.iter().map(|t| (t.0, t.1)).collect()), lines)
            }
        })
    };
    // (Where the GPU falls silent a bot searches without it for the rest of the move. Here the move is thought over again, with a new tree and all of its time,
    // and told: a busy Mac says nothing about the two searches.)
    let ask = |by: &mut Side, old: Option<&State>, s: &State, think: Duration, most: u32| -> ([Vec<(RawTurn, u32)>; 2], u32, f64) {
        for again in 0..5 {
            let begun = Instant::now();
            match once(by, if again == 0 { old } else { None }, s, begun, think, most) {
                Ok((root, lines)) => return (root, lines, (begun.elapsed().as_secs_f64() - think.as_secs_f64()) * 1e3),
                Err(why) => println!("LOST tick {}: {why} after {:.0} ms; the move is thought over again", s.tick, begun.elapsed().as_secs_f64() * 1e3),
            }
            let from = Instant::now();
            while !match by { Side::Waves(w) => w.recover(), Side::Joint(j, _) => j.recover(), Side::Twin(j, _) => j.recover(), Side::Flow(f, _) => f.recover() } {
                assert!(from.elapsed().as_secs() < 30, "the GPU has not ended what it was given for 30 s");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        panic!("the GPU gave no answer five times in a row")
    };
    // PLAY_SEATS=40:300: no games, but what each search thinks of so many positions after so many ms, and of the same ones with the two
    // fighters exchanged. The two have to be opposite: what they come to together is how much the search leans to the first fighter.
    if let Some((many, long)) = std::env::var("PLAY_SEATS").ok().and_then(|v| v.split_once(':').map(|(a, b)| (a.parse::<usize>().unwrap(), Duration::from_millis(b.parse::<u64>().unwrap())))) {
        let game = victris_gpusearch::game::game(&e, &net, cfg, 4 * many);
        let mut all = vec![Vec::new(); by.len()];
        for k in 0..many {
            let s = game[4 * k + 1].0;
            let mut t = s;
            t.fighters.swap(0, 1);
            for p in &mut t.projectiles { p.owner = 1 - p.owner; }
            for p in &mut t.areas { p.owner = 1 - p.owner; }
            let mut line = format!("{k}:");
            for (p, q) in by.iter_mut().enumerate() {
                let v = [&s, &t].map(|s| {
                    let l = ask(q, None, s, long, u32::MAX).1;
                    (match q { Side::Waves(w) => w.value(), Side::Flow(f, _) => f.value(), Side::Joint(j, _) => j.value(), Side::Twin(j, _) => j.value() } as f64, l)
                });
                all[p].push((v[0].0 + v[1].0) / 2.0);
                line += &format!("  {} {:.4} and {:.4} ({} lines)", a[5 + p], v[0].0, v[1].0, v[0].1);
            }
            println!("{line}");
        }
        for (p, v) in all.iter().enumerate() {
            let n = v.len() as f64;
            let m = v.iter().sum::<f64>() / n;
            let sd = (v.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (n - 1.0)).sqrt();
            println!("{} leans to the first fighter by {m:+.4} +- {:.4}, more than 0 in {} of {}", a[5 + p], 1.96 * sd / n.sqrt(), v.iter().filter(|x| **x > 0.0).count(), v.len());
        }
        return;
    }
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
        let value = |by: &mut Side| match by { Side::Waves(w) => w.value(), Side::Flow(f, _) => f.value(), Side::Joint(j, _) => j.value(), Side::Twin(j, _) => j.value() };
        // (PLAY_LOOK=60:1500 and PLAY_JUDGES=2: any number of ways, and the last two are the judges. The trees of the others are all kept through the whole game,
        // and every eighth position is judged: `off` the part of the lines at other turns, `gives` how much less a judge thinks of the turn that a way tried most
        // than of its own, both fighters together, `value` how far off that is; the mean of the judges. `uneven`: how much better its best turn is than all its lines on
        // average, both fighters together: near 0 for a search that goes where it is best.)
        if let Some(judges) = std::env::var("PLAY_JUDGES").ok().map(|v| v.parse::<usize>().unwrap()) {
            let long_game = victris_gpusearch::game::game(&e, &net, cfg, 8 * ticks);
            let ways = by.len() - judges;
            let mut all = vec![Vec::<[f64; 5]>::new(); ways];
            let worth = |by: &mut Side| -> ([Vec<(RawTurn, u32, f32)>; 2], f64) { match by { Side::Waves(w) => (w.root(), w.value() as f64), Side::Flow(f, _) => (f.root(), f.value() as f64), Side::Joint(j, _) => (j.root(), j.value() as f64), Side::Twin(j, _) => (j.root(), j.value() as f64) } };
            // more lines for a turn that a judge had few for, so that it doesn't look worse than it is
            let more = |by: &mut Side, x: usize, t: &RawTurn, s: &State| for _ in 0..5 {
                let until = Some(Instant::now() + Duration::from_millis(250));
                if match by { Side::Waves(w) => w.ponder(x, t, u32::MAX, until, 2).is_ok(), Side::Flow(f, out) => f.ponder(x, t, u32::MAX, until, *out).is_ok(), Side::Joint(j, out) => j.ponder(x, t, u32::MAX, until, *out).is_ok(), Side::Twin(j, out) => j.ponder(x, t, u32::MAX, until, *out).is_ok() } { return; }
                println!("LOST tick {}: no answer for a closer look", s.tick);
                while !match by { Side::Waves(w) => w.recover(), Side::Joint(j, _) => j.recover(), Side::Twin(j, _) => j.recover(), Side::Flow(f, _) => f.recover() } { std::thread::sleep(Duration::from_millis(5)); }
                ask(by, None, s, Duration::from_millis(long), u32::MAX);
            };
            let mut old: Option<State> = None;
            for k in 0..8 * ticks {
                let now = &long_game[k].0;
                let truth: Vec<_> = if k % 8 == 7 { by[ways..].iter_mut().map(|q| { ask(q, None, now, Duration::from_millis(long), u32::MAX); worth(q) }).collect() } else { Vec::new() };
                // the turns that the ways would play, worked out closer by the judges where they had few lines: how much less they are worth than the judge's own
                let mut line = format!("{k}: tick {}, value{};", now.tick, truth.iter().map(|t| format!(" {:.4}", t.1)).collect::<String>());
                for p in 0..ways {
                    let (_, l, _) = ask(&mut by[p], old.as_ref(), now, times[p], u32::MAX);
                    if truth.is_empty() { continue; }
                    let (root, v) = worth(&mut by[p]);
                    let uneven: f64 = [0, 1].map(|x| {
                        let all = root[x].iter().map(|t| t.1 as f64).sum::<f64>().max(1.0);
                        root[x].iter().filter(|t| t.1 as f64 >= 0.02 * all).map(|t| t.2 as f64).fold(-9.0, f64::max) - root[x].iter().map(|t| t.1 as f64 * t.2 as f64).sum::<f64>() / all
                    }).iter().sum();
                    let mut r = [0.0, 0.0, 0.0, l as f64, uneven];
                    for (j, (t, w)) in truth.iter().enumerate() {
                        r[2] += (v - w).abs() / judges as f64;
                        for x in 0..2 {
                            let sum = |l: &[(RawTurn, u32, f32)]| l.iter().map(|t| t.1 as f64).sum::<f64>().max(1.0);
                            let (a, b) = (sum(&root[x]), sum(&t[x]));
                            let of = |turn: &RawTurn| t[x].iter().find(|u| u.0 == *turn && u.1 > 0);
                            let (own, best) = (root[x].iter().max_by_key(|t| t.1).unwrap(), t[x].iter().max_by_key(|t| t.1).unwrap());
                            r[0] += 0.5 * (1.0 - root[x].iter().map(|t| (t.1 as f64 / a).min(of(&t.0).map_or(0.0, |u| u.1 as f64 / b))).sum::<f64>()) / judges as f64;
                            if own.0 != best.0 && of(&own.0).is_none_or(|u| (u.1 as f64) < 0.1 * b) { more(&mut by[ways + j], x, &own.0, now); }
                            let now_worth = worth(&mut by[ways + j]).0[x].iter().find(|u| u.0 == own.0).map_or(-1.0, |u| u.2);
                            r[1] += if own.0 == best.0 { 0.0 } else { (best.2 - now_worth) as f64 / judges as f64 };
                        }
                    }
                    line += &format!("  {} {l} lines, off {:.3} gives {:.4} value {:.4} uneven {:.4};", a[5 + p], r[0], r[1], r[2], r[4]);
                    all[p].push(r);
                }
                if !truth.is_empty() { println!("LOOK {line}"); }
                old = Some(*now);
            }
            for (p, r) in all.iter().enumerate() {
                let n = r.len() as f64;
                let f = |i: usize| { let m = r.iter().map(|r| r[i]).sum::<f64>() / n; (m, 1.96 * r.iter().map(|r| (r[i] - m).powi(2)).sum::<f64>().sqrt() / n) };
                println!("KEPT {}: off {:.3} +-{:.3}, gives {:.5} +-{:.5}, value {:.4} +-{:.4}, uneven {:.4} +-{:.4}, {:.0} lines", a[5 + p], f(0).0, f(0).1, f(1).0, f(1).1, f(2).0, f(2).1, f(4).0, f(4).1, f(3).0);
            }
            return;
        }
        // (PLAY_LOOK=20:2000 with a third search named after B: it is the judge, and both trees are kept through the whole game)
        if by.len() > 2 {
            let long_game = victris_gpusearch::game::game(&e, &net, cfg, 8 * ticks);
            let (mut all, mut old, mut told) = ([[0f64; 4]; 2], None, 0.0);
            for k in 0..8 * ticks {
                let now = &long_game[k].0;
                let judged = k % 8 == 7;
                let mut line = String::new();
                let truth = if judged { let r = ask(&mut by[2], None, now, Duration::from_millis(long), u32::MAX).0; line = format!("{k}: value {:.3};", value(&mut by[2])); told += 1.0; Some((r, value(&mut by[2]))) } else { None };
                for p in 0..2 {
                    let (root, l, _) = ask(&mut by[p], old.as_ref(), now, think, u32::MAX);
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
            let (truth, _, _) = ask(&mut by[1], None, now, Duration::from_millis(long), u32::MAX);
            let v = value(&mut by[1]);
            let mut line = format!("{k}: value {v:.3};");
            for (p, q) in by.iter_mut().enumerate() {
                for kept in 0..2 {
                    if kept == 1 { ask(q, None, old, think, u32::MAX); }
                    let (root, l, _) = ask(q, if kept == 1 { Some(old) } else { None }, now, think, u32::MAX);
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
    // PLAY_JUDGE=6:1500 and more searches named after B: every sixth move each of those looks at the position with a new tree for so
    // many ms and tells what the turns of A and of B give up against its own choice (its means), and what the two think the position is
    // worth for the one who is A.
    let judged = std::env::var("PLAY_JUDGE").ok().and_then(|v| v.split_once(':').map(|(a, b)| (a.parse::<u32>().unwrap(), Duration::from_millis(b.parse::<u64>().unwrap()))));
    // (PLAY_FROM=250: from that tick on; PLAY_TILL: and up to that one)
    let ticks_of = |name: &str, or: i32| std::env::var(name).ok().map_or(or, |v| v.parse::<i32>().unwrap());
    let (judge_from, judge_till) = (ticks_of("PLAY_FROM", 12), ticks_of("PLAY_TILL", i32::MAX));
    // (PLAY_APART=0.02: only where A and B are that far apart on what the position is worth; `@150` behind a judge: its own time)
    let apart = std::env::var("PLAY_APART").ok().map_or(0.0, |v| v.parse::<f32>().unwrap());
    let worth = |by: &mut Side| -> ([Vec<(RawTurn, u32, f32)>; 2], f32) { match by { Side::Waves(w) => (w.root(), w.value()), Side::Flow(f, _) => (f.root(), f.value()), Side::Joint(j, _) => (j.root(), j.value()), Side::Twin(j, _) => (j.root(), j.value()) } };
    let say = std::env::var("PLAY_SAY").ok().map(|v| v.parse::<f64>().unwrap());
    let anew = std::env::var_os("PLAY_NEW").is_some();
    let each_move = std::env::var_os("PLAY_MOVES").is_some();
    // (PLAY_TURNS=1: a line TURN in JSON for every tick at which someone can act: both turns, what each side had for its own and thinks the position is worth for A,
    // and its first turns by lines for itself and for the other. With the START line before a game it can be played again: `new_match(seed)`, these turns, and idle at every other tick)
    let turns_told = std::env::var_os("PLAY_TURNS").is_some();
    let named = |t: &RawTurn| -> String {
        use victris_engine::turn::{AttackIn, DirIn, ShoutIn, TargetIn};
        let mut o = Vec::new();
        match t.mv { DirIn::None => {} DirIn::Dir(d) => o.push(format!("step {d}")), ref x => o.push(format!("step {x:?}")) }
        match t.dash { DirIn::None => {} DirIn::Dir(d) => o.push(format!("dash {d}")), ref x => o.push(format!("dash {x:?}")) }
        match t.attack { AttackIn::None => {} AttackIn::Named { attack, target: TargetIn::Tile(p) } => o.push(format!("attack {attack} at {p:?}")), ref x => o.push(format!("{x:?}")) }
        match t.shout { ShoutIn::None => {} ref x => o.push(format!("shout {x:?}")) }
        if o.is_empty() { "idle".into() } else { o.join(", ") }
    };
    let mut got = Vec::new();
    for k in first..first + pairs {
        let mut both = 0.0;
        for swap in 0..2 {
            let (mut s, mut rng) = (e.new_match(9000 + k as i64), Rng::new(177 + k as u64));
            let (mut before, mut moves, mut lines, mut late): (Option<State>, u32, [f64; 2], [f64; 2]) = (None, 0, [0.0; 2], [0.0; 2]);
            let mut sums = vec![[0f64; 6]; by.len()];
            let mut store = [(0u64, 0f64, 0u64, 0u64); 2];
            if turns_told { println!("START {{\"game\":{},\"seed\":{},\"seat_of_A\":{swap}}}", 2 * k + swap, 9000 + k); }
            while s.result.is_none() {
                let mut pair = [RawTurn::IDLE; 2];
                if (0..2).any(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle) {
                    moves += 1;
                    let mut lines_of = [0f64; 2];
                    for (p, q) in by.iter_mut().take(2).enumerate() {
                        let seat = p ^ swap;
                        let (root, l, ms) = ask(q, before.as_ref(), &s, times[p], most[p]);
                        lines_of[p] = l as f64;
                        // PLAY_SAY=0.3 in the environment: a move with fewer lines than that part of the ones before it on average is told
                        if say.is_some_and(|f| moves > 1 && (l as f64) < f * lines[p] / (moves - 1) as f64) {
                            let how = match q {
                                Side::Waves(w) => { let t = w.told(); format!("moved {:?}, {:?}", w.moved, t) }
                                Side::Joint(j, _) => { let t = j.waves.told(); format!("{:?}, moved {:?}, {:?}", j.did, j.waves.moved, t) }
                                Side::Twin(j, _) => { let t = j.waves.told(); format!("{:?}, moved {:?}, {:?}", j.did, j.waves.moved, t) }
                                Side::Flow(..) => String::new(),
                            };
                            println!("FEW {} tick {} {}: {l} new lines on top of {}, {ms:.1} ms late; {how}", 2 * k + swap, s.tick, ["A", "B"][p], root[0].iter().map(|t| t.1 as u64).sum::<u64>() - l as u64);
                        }
                        if let (true, Side::Waves(w)) = (each_move, &mut *q) {
                            let (t, all) = (w.told(), w.visits());
                            // (a new tree counts its moves from 0 again)
                            let was = std::mem::replace(&mut store[p], (w.moved.0 as u64, w.moved.1, t.waves as u64, t.capped as u64));
                            let (moved, took) = if w.moved.0 as u64 >= was.0 { (w.moved.0 as u64 - was.0, w.moved.1 - was.1) } else { (w.moved.0 as u64, w.moved.1) };
                            let since = |now: u32, was: u64| if now as u64 >= was { now as u64 - was } else { now as u64 };
                            println!("STORE {} {} {}: {l} new on {}, {} positions, {} with lists, room {}, moved {moved} times in {:.1} ms, {} waves, {} dropped, {ms:.1} ms late", 2 * k + swap, s.tick, ["A", "B"][p], all.saturating_sub(l), t.nodes, t.grown, rooms[0], took * 1e3, since(t.waves, was.2), since(t.capped, was.3));
                        }
                        (lines[p], late[p]) = (lines[p] + l as f64, late[p].max(ms));
                        pair[seat] = pick(&root[seat], if s.tick < 12 { 1.0 } else { 0.0 }, &mut rng);
                    }
                    if turns_told {
                        let mut line = format!("TURN {{\"game\":{},\"tick\":{},\"hp\":[{},{}]", 2 * k + swap, s.tick, s.fighters[swap].hp, s.fighters[1 - swap].hp);
                        for p in 0..2 {
                            let (root, v) = worth(&mut by[p]);
                            let seat = p ^ swap;
                            let all = |x: usize| root[x].iter().map(|t| t.1 as f64).sum::<f64>().max(1.0);
                            let first = |x: usize, many: usize| { let mut l: Vec<_> = root[x].iter().collect(); l.sort_by_key(|t| std::cmp::Reverse(t.1)); l.iter().take(many).map(|t| format!("[\"{}\",{:.3},{:.4}]", named(&t.0), t.1 as f64 / all(x), t.2)).collect::<Vec<_>>().join(",") };
                            let mine = root[seat].iter().find(|t| t.0 == pair[seat]).map_or((0.0, 9.0), |t| (t.1 as f64 / all(seat), t.2));
                            line += &format!(",\"{}\":{{\"turn\":\"{}\",\"part\":{:.3},\"worth\":{:.4},\"for_A\":{:.4},\"new_lines\":{},\"lines\":{},\"own\":[{}],\"other\":[{}]}}", ["A", "B"][p], named(&pair[seat]), mine.0, mine.1, v * [1.0, -1.0][swap], lines_of[p], all(seat), first(seat, 4), first(1 - seat, 3));
                        }
                        println!("{line}}}");
                    }
                    // (memory that nothing asked for a second is not at hand any more)
                    for q in by.iter_mut().skip(2) { match q { Side::Waves(w) => w.sea.stay_ready(), Side::Flow(f, _) => f.chip.stay_ready(), Side::Joint(j, _) => { j.waves.sea.stay_ready(); j.flow.chip.stay_ready() }, Side::Twin(j, _) => { j.waves.sea.stay_ready(); j.flow.chip.stay_ready() } } }
                    if let Some((_, long)) = judged.filter(|j| s.tick >= judge_from.max(12) && s.tick <= judge_till && moves % j.0 == 0 && (apart == 0.0 || (worth(&mut by[0]).1 - worth(&mut by[1]).1).abs() >= apart)) {
                        let sign = [1.0, -1.0][swap] as f64;
                        let own = [0, 1].map(|p| worth(&mut by[p]).1 as f64 * sign);
                        let mut odd = String::new();
                        let mut line = format!("JUDGE {} tick {} hp {} {}, A thinks {:.3}, B {:.3};", 2 * k + swap, s.tick, s.fighters[swap].hp, s.fighters[1 - swap].hp, own[0], own[1]);
                        for j in 2..by.len() {
                            let l = ask(&mut by[j], None, &s, if a[5 + j].contains('@') { times[j] } else { long }, most[j]).1;
                            let (root, v) = worth(&mut by[j]);
                            let v = v as f64 * sign;
                            let gave = [0, 1].map(|p| {
                                let l = &root[p ^ swap];
                                if !(s.fighters[p ^ swap].alive && s.fighters[p ^ swap].state == FState::Idle) { return (0.0, 1.0); }
                                let (best, all) = (l.iter().max_by_key(|t| t.1).unwrap(), l.iter().map(|t| t.1 as f64).sum::<f64>());
                                let gave = l.iter().find(|t| t.0 == pair[p ^ swap]).map_or((9.0, 0.0), |t| ((best.2 - t.2) as f64, t.1 as f64 / all));
                                // (a move it thinks little of: what the one who played it had for it and for the judge's own)
                                if gave.1 < 0.05 && gave.0 > 0.004 {
                                    let own = worth(&mut by[p]).0;
                                    let (o, had) = (&own[p ^ swap], lines_of[p]);
                                    let say = |t: &RawTurn| o.iter().position(|u| u.0 == *t).map_or("not on its list".into(), |i| format!("{} lines at {:.4}, {i} of {}, by the judge {:?}", o[i].1, o[i].2, o.len(), l.iter().find(|u| u.0 == *t).map(|u| (u.1, u.2))));
                                    odd += &format!("\n   {} had {} lines, {had:.0} of them new; played {:?}: {}; the judge's {:?}: {}", ["A", "B"][p], o.iter().map(|t| t.1 as u64).sum::<u64>(), pair[p ^ swap], say(&pair[p ^ swap]), best.0, say(&best.0));
                                }
                                gave
                            });
                            line += &format!(" {} ({l}): {v:.3}, A gives up {:.4} (has {:.2}), B {:.4} ({:.2});", a[5 + j], gave[0].0, gave[0].1, gave[1].0, gave[1].1);
                            for (t, x) in sums[j].iter_mut().zip([1.0, gave[0].0, gave[1].0, own[0] - v, own[1] - v, (own[0] - v).abs() - (own[1] - v).abs()]) { *t += x; }
                        }
                        println!("{line}{odd}");
                    }
                } else {
                    // (nobody can do anything this tick: the trees go along)
                    if !anew {
                    for q in by.iter_mut().take(2) { ask(q, before.as_ref(), &s, Duration::ZERO, u32::MAX); }
                    }
                }
                // (PLAY_NEW in the environment: a new tree for every move)
                before = if anew { None } else { Some(s) };
                e.step(&mut s, &pair);
            }
            let z = outcome(&s).unwrap_or(0.0) as f64;
            let points = (1.0 + if swap == 0 { z } else { -z }) / 2.0;
            let each = lines.map(|l| l / moves.max(1) as f64);
            println!("GAME {} {points} {} ticks {} lines {:.0} {:.0} late {:.1} {:.1}", 2 * k + swap, (s.fighters[swap].hp - s.fighters[1 - swap].hp).clamp(-100, 100), s.tick, each[0], each[1], late[0], late[1]);
            for (j, t) in sums.iter().enumerate().filter(|t| t.1[0] > 0.0) {
                println!("JUDGED {} by {}: {} moves, A gives up {:.4} a move, B {:.4}; A thinks {:+.4} more of A's place than the judge, B {:+.4}; A is off by {:+.4} more", 2 * k + swap, a[5 + j], t[0], t[1] / t[0], t[2] / t[0], t[3] / t[0], t[4] / t[0], t[5] / t[0]);
            }
            both += points / 2.0;
        }
        got.push(both);
    }
    let c = got.len() as f64;
    let m = got.iter().sum::<f64>() / c;
    let sd = (got.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (c - 1.0).max(1.0)).sqrt();
    println!("{} v {} on {}, {} ms a move: {} games, A scored {:.1}% +- {:.1}", a[5], a[6], a[0], think.as_millis(), 2 * got.len(), 100.0 * m, 196.0 * sd / c.sqrt());
}
