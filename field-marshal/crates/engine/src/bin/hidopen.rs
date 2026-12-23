//! hidopen LIST DIR PACK..: what comes of the openings one side has right after a turn in which neither saw the other. A line for each such turn and side:
//! game and side, its name and the other's, tick, turns they had not seen each other, 1 if they see each other now, tiles between them, its last move (0
//! stood, 1 a step, 2 a dash), waits of its dash and step, whether it has the power-up and whether the other has it; the best setup the other has against
//! it in the packs (`net`, `gain`) and the best it has itself; then the hp it loses in 1, 3, 5 and 10 ticks, the same for the other, and what of its own
//! 3 ticks was a push or a wall; at last what a dash or step beside it and a push into a wall would cost it now (`caught`), and what of its next tick was a
//! push or a wall.
//!
//! hidopen --moves WEIGHTS.f32 WHO LIST DIR PACK..: what `Unseen::openings` says of the move played in every hidden turn of the sides whose opponent's name
//! begins with WHO: game and side, tick, turns not seen, the move, whether the plan is to track; its danger and its four openings, each less the mean over
//! the moves there were; the four themselves; hp less the other's won in 3, 5, 10 and 20 ticks.
//! hidopen --real WEIGHTS.f32 WHO LIST DIR PACK..: a line for every move there was in every such turn, made in place of the one played with the other's own
//! turn beside it (it can't know ours): game and side, tick, turns not seen, the move, 1 for the played one, its danger and four openings as said, then what
//! it really opened: 1 if they see each other, and the gain of the best setup the other had, and we.
//! hidopen --why WEIGHTS.f32 WHO LIST DIR PACK..: a line for each such turn after which the other really had a setup on us of 5 hp or more: game and side, tick,
//! turns not seen, the move, 1 if they see each other, its gain, the hp said for it (seen and hidden); how likely the picture had their tile after the turn, and
//! their tile with their waits; how likely their gun ready; what their step, dash, gun, push and frost really waited for; the power-up of theirs, really
//! and as far as known.
//! (MAP=pillars-21 in the environment for another map.)
//! hidopen --tried WEIGHTS.f32 OUT DIR PACK..: the lines of `hidroll` once more with the four openings of the move behind them.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::{turn_of, MoveMap, GOS};
use victris_engine::observe::{can_see, View};
use victris_engine::openings::{stands, Open};
use victris_engine::seek::Plan;
use victris_engine::stayout::go_of;
use victris_engine::unseen::{Tables, Unseen};
use victris_engine::replay::parse_replay;
use victris_engine::setuppack::Pack;
use victris_engine::state::State;
use victris_engine::step::step_events;
use victris_engine::{Engine, RawTurn};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args[0].starts_with("--") {
        return moves(&args);
    }
    let list: Vec<String> = std::fs::read_to_string(&args[0]).unwrap().lines().map(|l| l.split('\t').next().unwrap().to_string()).collect();
    let bytes: Vec<Vec<u8>> = args[2..].iter().map(|f| std::fs::read(f).unwrap()).collect();
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..3 {
            sc.spawn(|| {
                let (mut packs, mut maps): (Vec<Pack>, Option<MoveMap>) = Default::default();
                while let Some(id) = list.get(next.fetch_add(1, Relaxed)) {
                    let Some(r) = std::fs::read_to_string(format!("{}/{id}.jsonl", args[1])).ok().and_then(|t| parse_replay(&t).ok()) else { continue };
                    let e = &r.engine;
                    if packs.is_empty() {
                        packs = bytes.iter().map(|b| Pack::from_bytes(e, b).unwrap()).collect();
                    }
                    print!("{}", lines(e, maps.get_or_insert_with(|| MoveMap::new(e, |_| true)), &packs, id, &r));
                }
            });
        }
    });
}

/// What `s` lets the other do to fighter `i` in the next turn if that one stays: come beside it in one move and push it into a wall, in hp.
fn caught(e: &Engine, m: &MoveMap, s: &State, i: usize) -> i32 {
    let (me, it) = (&s.fighters[i], &s.fighters[1 - i]);
    if it.cd_attack[2] > 0 || it.state != victris_engine::FState::Idle {
        return 0;
    }
    let a = me.pos;
    let hits = (0..GOS).filter(|g| if *g == 0 { true } else if *g < 9 { it.cd_move == 0 } else { it.cd_dash == 0 }).any(|g| {
        let b = m.tile(m.after(m.tile_at(a), m.tile_at(it.pos), 0, g).1);
        let d = [a[0] - b[0], a[1] - b[1]];
        chebyshev(a, b) == 1 && (1..=3).any(|k| !m.is_floor([a[0] + d[0] * k, a[1] + d[1] * k]))
    });
    if !hits { 0 } else if it.power_until > s.tick { 22 } else { 15 }
}

fn lines(e: &Engine, m: &MoveMap, packs: &[Pack], id: &str, r: &victris_engine::replay::Replay) -> String {
    let mut boards = vec![e.new_match(r.seed)];
    // by turn, what of each side's hp went to a push or a wall
    let (mut walls, mut events): (Vec<[i32; 2]>, Vec<Event>) = Default::default();
    for t in &r.ticks {
        let mut s = *boards.last().unwrap();
        if s.result.is_some() {
            break;
        }
        let mut lost = [0; 2];
        step_events(&e.rules, &e.map, &mut s, &t.turns, &mut events);
        for x in events.iter() {
            match x {
                Event::Hit { target, damage, attack, .. } if *attack == 2 => lost[*target as usize - 1] += damage,
                Event::WallSlam { target, damage, .. } => lost[*target as usize - 1] += damage,
                _ => {}
            }
        }
        walls.push(lost);
        boards.push(s);
    }
    let sees = |s: &State| can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
    let best = |s: &State, x: usize| packs.iter().filter_map(|p| p.on(s, x).map(|on| (p.win(on).net, p.win(on).gain))).fold((0.0, 0.0), |a: (f32, f32), b| if b.0 > a.0 { b } else { a });
    let (mut since, mut out) = (0, String::new());
    for k in 1..boards.len() {
        if sees(&boards[k - 1]) {
            since = 0;
            continue;
        }
        since += 1;
        let (s, now) = (&boards[k], &boards[k].fighters);
        if s.result.is_some() {
            break;
        }
        let of = [best(s, 0), best(s, 1)];
        let lost = |i: usize, n: usize| now[i].hp - boards[(k + n).min(boards.len() - 1)].fighters[i].hp;
        for i in 0..2 {
            let (f, o) = (&now[i], 1 - i);
            let went = match chebyshev(boards[k - 1].fighters[i].pos, f.pos) { 0 => 0, 1 => 1, _ => 2 };
            let power = |j: usize| (now[j].power_until > s.tick) as u8;
            out += &format!("{id}-{i}\t{}\t{}\t{k}\t{since}\t{}\t{}\t{went}\t{}\t{}\t{}\t{}", r.bots[i], r.bots[o], sees(s) as u8, chebyshev(now[0].pos, now[1].pos), f.cd_dash, f.cd_move, power(i), power(o));
            out += &format!("\t{:.1}\t{:.1}\t{:.1}\t{:.1}", of[o].0, of[o].1, of[i].0, of[i].1);
            for j in [i, o] {
                out += &[1, 3, 5, 10].map(|n| format!("\t{}", lost(j, n))).join("");
            }
            out += &format!("\t{}", walls[k..(k + 3).min(walls.len())].iter().map(|w| w[i]).sum::<i32>());
            out += &format!("\t{}\t{}\n", caught(e, m, s, i), walls.get(k).map_or(0, |w| w[i]));
        }
    }
    out
}

/// `Unseen` through a game for one side, asked before each of its turns.
fn through(e: &Engine, t: &Tables, r: &victris_engine::replay::Replay, i: usize, mut asked: impl FnMut(usize, &Unseen, &State)) -> Vec<i32> {
    let (mut s, mut u, mut ahead) = (e.new_match(r.seed), Unseen::new(t), Vec::new());
    for (k, turn) in r.ticks.iter().enumerate() {
        ahead.push(s.fighters[i].hp - s.fighters[1 - i].hp);
        if s.result.is_some() {
            break;
        }
        u.told(&View::from_state(e, &s, i));
        if !can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) {
            asked(k, &u, &s);
        }
        e.step(&mut s, &turn.turns);
    }
    ahead
}

/// Every move with no attack, and the one made with the attack it was made with.
fn opens(e: &Engine, u: &Unseen, packs: &[Pack], s: &State, i: usize, made: Option<&RawTurn>) -> Vec<Option<Open>> {
    let of = |j: usize| s.fighters[j].cd_attack;
    let turns: Vec<RawTurn> = (0..GOS).map(|g| made.filter(|t| go_of(t) == g).copied().unwrap_or(turn_of(g))).collect();
    u.openings(packs, &stands(e, u.t.m, s, i, &turns), [of(1 - i)[2], of(1 - i)[0]])
}

fn moves(args: &[String]) {
    let (tried, real, why) = (args[0] == "--tried", args[0] == "--real", args[0] == "--why");
    let e = &Engine::shipped(&std::env::var("MAP").unwrap_or("columns-21".into()));
    let facts = &Facts::of_feet(e);
    let w: Vec<f32> = std::fs::read(&args[1]).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    let t = &Tables::new(e, facts, w);
    let (from, dir, files) = if tried { (&args[2], &args[3], &args[4..]) } else { (&args[3], &args[4], &args[5..]) };
    let packs: &Vec<Pack> = &files.iter().map(|f| Pack::from_bytes(e, &std::fs::read(f).unwrap()).unwrap()).collect();
    let text = std::fs::read_to_string(from).unwrap();
    // (by game, the lines to add to)
    let mut games: Vec<(String, Vec<&str>)> = Vec::new();
    for l in text.lines() {
        let id = l.split('\t').next().unwrap();
        let id = if tried { &id[..id.len() - 2] } else { id };
        match games.iter_mut().find(|g| g.0 == id) {
            Some(g) => g.1.push(l),
            None => games.push((id.to_string(), vec![l])),
        }
    }
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..3 {
            sc.spawn(|| loop {
                let Some((id, lines)) = games.get(next.fetch_add(1, Relaxed)) else { return };
                let Some(r) = std::fs::read_to_string(format!("{dir}/{id}.jsonl")).ok().and_then(|t| parse_replay(&t).ok()) else { continue };
                let four = |o: &Open| [o.seen, o.hidden, o.ours_seen, o.ours_hidden];
                let list = |x: &[f32]| x.iter().map(|x| format!("{x:.4}")).collect::<Vec<_>>().join("\t");
                for i in 0..2 {
                    let mut out = String::new();
                    if tried {
                        through(e, t, &r, i, |k, u, s| {
                            let mut all = None;
                            for l in lines {
                                let f: Vec<&str> = l.split('\t').collect();
                                if f[0].ends_with(&format!("-{i}")) && f[1] == k.to_string() {
                                    let all = all.get_or_insert_with(|| opens(e, u, packs, s, i, None));
                                    if let Some(o) = all[f[4].parse::<usize>().unwrap()].as_ref() {
                                        out += &format!("{l}\t{}\n", list(&four(o)));
                                    }
                                }
                            }
                        });
                    } else if r.bots[1 - i].starts_with(&args[2]) {
                        let (mut rows, mut since, mut last) = (Vec::new(), 0, 0);
                        let ahead = through(e, t, &r, i, |k, u, s| {
                            since = if k == last + 1 { since + 1 } else { 1 };
                            last = k;
                            let go = go_of(&r.ticks[k].turns[i]);
                            let (all, Some(risk)) = (opens(e, u, packs, s, i, Some(&r.ticks[k].turns[i])), u.risk_hp()) else { return };
                            if why {
                                let (Some(o), mut s) = (all[go].as_ref(), *s) else { return };
                                let known = u.their_power() > s.tick;
                                e.step(&mut s, &r.ticks[k].turns);
                                let gain = packs.iter().filter_map(|p| p.on(&s, 1 - i).map(|on| p.win(on))).max_by(|a, b| a.net.total_cmp(&b.net)).map_or(0.0, |w| w.gain);
                                if gain >= 5.0 {
                                    let f = &s.fighters[1 - i];
                                    let sees = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
                                    let b = t.m.place(t.m.tile_at(f.pos));
                                    let there = &u.next()[0][0].0[b * t.w..][..t.w];
                                    let near = t.near(f.cd_move, f.cd_dash, f.state != victris_engine::FState::Idle);
                                    rows.push((usize::MAX, format!("{id}-{i}\t{k}\t{since}\t{go}\t{}\t{gain:.1}\t{:.3}\t{:.3}\t{:.4}\t{:.4}\t{:.3}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", sees as u8, o.seen, o.hidden, there.iter().sum::<f32>(), there[near], u.their_gun(0)[0], f.cd_move, f.cd_dash, f.cd_attack[1], f.cd_attack[2], f.cd_attack[0], (f.power_until > s.tick) as u8, known as u8)));
                                }
                                return;
                            }
                            if real {
                                for g in 0..all.len() {
                                    let (Some(o), Some(risk)) = (all[g].as_ref(), risk[g]) else { continue };
                                    let (mut s, mut both) = (*s, r.ticks[k].turns);
                                    if g != go {
                                        both[i] = turn_of(g);
                                    }
                                    e.step(&mut s, &both);
                                    let sees = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
                                    let best = |x: usize| packs.iter().filter_map(|p| p.on(&s, x).map(|on| p.win(on))).max_by(|a, b| a.net.total_cmp(&b.net)).map_or(0.0, |w| w.gain);
                                    rows.push((usize::MAX, format!("{id}-{i}\t{k}\t{since}\t{g}\t{}\t{risk:.4}\t{}\t{}\t{:.1}\t{:.1}", (g == go) as u8, list(&four(o)), sees as u8, best(1 - i), best(i))));
                                }
                                return;
                            }
                            let Some(o) = all[go].as_ref() else { return };
                            let five = |g: usize| all[g].as_ref().map(|o| { let f = four(o); [risk[g].unwrap_or(0.0), f[0], f[1], f[2], f[3]] });
                            let each: Vec<[f32; 5]> = (0..all.len()).filter_map(five).collect();
                            let mean: [f32; 5] = std::array::from_fn(|j| each.iter().map(|x| x[j]).sum::<f32>() / each.len() as f32);
                            let had = five(go).unwrap();
                            let track = u.reasons().is_some_and(|r| r.plan() == Plan::Track);
                            rows.push((k, format!("{id}-{i}\t{k}\t{since}\t{go}\t{}\t{}\t{}", track as u8, list(&std::array::from_fn::<f32, 5, _>(|j| had[j] - mean[j])), list(&four(o)))));
                        });
                        for (k, row) in rows {
                            if real || why {
                                out += &format!("{row}\n");
                                continue;
                            }
                            out += &format!("{row}\t{}\n", [3, 5, 10, 20].map(|n| (ahead[(k + n).min(ahead.len() - 1)] - ahead[k]).to_string()).join("\t"));
                        }
                    }
                    print!("{out}");
                }
            });
        }
    });
}
