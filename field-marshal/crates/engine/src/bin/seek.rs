//! seek WEIGHTS LIST DIR [--games N] [--who NAME]: `Unseen::nudge` (track or explore while neither sees the other) on recorded
//! games. How often each plan is taken and how the moves really made agree with it, for WHO and for the bots against it; and the
//! same turns played on for `ON` ticks with our fighter going by the nudge alone and the other one as it really went: how soon
//! it is in sight and what we take on the way, against what really happened. Files as for `bin/unseen`.
//! --show ID:TICK:SEAT..: these turns alone, with all that is made of them.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::map::PadKind;
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::{turn_of, wait_of, GOS};
use victris_engine::observe::View;
use victris_engine::replay::parse_replay;
use victris_engine::searcher::go_name;
use victris_engine::seek::Plan;
use victris_engine::state::{FState, State};
use victris_engine::stayout::go_of;
use victris_engine::unseen::{Tables, Unseen};
use victris_engine::{Engine, RawTurn};

/// Ticks a turn is played on for, and how many turns lie between two that are.
const ON: usize = 20;
const EVERY: usize = 8;

/// By who and plan: turns; what the move made and a move at random give up, in hp.
#[derive(Clone, Copy, Default)]
struct Made {
    n: f64,
    made: f64,
    any: f64,
}

/// By plan: turns played on; for our way by the nudge and the real one, how many saw the other in time, the ticks to that, pads taken.
#[derive(Clone, Copy, Default)]
struct Went {
    n: f64,
    seen: [f64; 2],
    ticks: [f64; 2],
    power: [f64; 2],
    health: [f64; 2],
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let of = |n: &str| args.windows(2).find(|a| a[0] == n).map(|a| a[1].clone());
    let games: usize = of("--games").map_or(60, |v| v.parse().unwrap());
    let who = of("--who").unwrap_or("songbirdx_com".into());
    let e = Engine::shipped("columns-21");
    let facts = Facts::of_feet(&e);
    let w: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[0]).unwrap()).unwrap();
    let t = Tables::new(&e, &facts, serde_json::from_value(w["weights"]["dark, after"].clone()).expect("the weights"));
    let list: Vec<String> = std::fs::read_to_string(&args[1]).unwrap().lines().filter(|l| l.contains(&who)).map(|l| l.split('\t').next().unwrap().to_string()).collect();
    if args.iter().any(|a| a == "--show") {
        args.iter().filter(|a| a.split(':').count() == 3).for_each(|a| show(&e, &t, &args[2], a));
        return;
    }
    let next = AtomicUsize::new(0);
    let all = Mutex::new(([[Made::default(); 2]; 2], [Went::default(); 2], 0.0f64));
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| loop {
                let k = next.fetch_add(1, Relaxed);
                let Some(id) = list.get(k).filter(|_| k < games) else { return };
                let Ok(text) = std::fs::read_to_string(format!("{}/{id}.jsonl", args[2])) else { continue };
                let Some(r) = parse_replay(&text).ok().filter(|r| r.engine.rules.hash == e.rules.hash) else { continue };
                let (mut made, mut went, mut spent) = ([[Made::default(); 2]; 2], [Went::default(); 2], 0.0);
                let mut both = [Unseen::new(&t), Unseen::new(&t)];
                let mut s = r.engine.new_match(r.seed);
                for (k, turn) in r.ticks.iter().enumerate() {
                    if s.result.is_some() {
                        break;
                    }
                    for i in 0..2 {
                        let v = View::from_state(&e, &s, i);
                        both[i].told(&v);
                        if v.enemy.is_some() {
                            continue;
                        }
                        let from = std::time::Instant::now();
                        let Some((plan, gives)) = both[i].nudge() else { continue };
                        spent += from.elapsed().as_secs_f64();
                        let theirs = (r.bots[i] == who) as usize;
                        let m = &mut made[theirs][plan as usize];
                        m.n += 1.0;
                        m.made += gives[go_of(&turn.turns[i])].unwrap_or(0.0) as f64;
                        m.any += gives.iter().flatten().sum::<f32>() as f64 / gives.iter().flatten().count() as f64;
                        if theirs == 0 && k % EVERY == 0 && k + ON < r.ticks.len() {
                            let w = &mut went[plan as usize];
                            w.n += 1.0;
                            for (way, by) in [Some(both[i].clone()), None].into_iter().enumerate() {
                                on(&e, s, i, &r.ticks[k..k + ON].iter().map(|x| x.turns).collect::<Vec<_>>(), by, way, w);
                            }
                        }
                    }
                    e.step(&mut s, &turn.turns);
                }
                let mut a = all.lock().unwrap();
                for (a, m) in a.0.iter_mut().flatten().zip(made.iter().flatten()) {
                    (a.n, a.made, a.any) = (a.n + m.n, a.made + m.made, a.any + m.any);
                }
                for (a, w) in a.1.iter_mut().zip(&went) {
                    a.n += w.n;
                    for x in 0..2 {
                        a.seen[x] += w.seen[x];
                        a.ticks[x] += w.ticks[x];
                        a.power[x] += w.power[x];
                        a.health[x] += w.health[x];
                    }
                }
                a.2 += spent;
            });
        }
    });
    let a = all.lock().unwrap();
    let turns: f64 = a.0.iter().flatten().map(|m| m.n).sum();
    println!("{:.0} us a turn for `nudge`", a.2 * 1e6 / turns);
    for (k, name) in [who.as_str(), "the bots against it"].iter().enumerate() {
        for plan in [Plan::Track, Plan::Explore] {
            let (m, both) = (&a.0[1 - k][plan as usize], a.0[1 - k].iter().map(|m| m.n).sum::<f64>());
            println!("{name}, {plan:?}: {:.0}% of its {both:.0} hidden turns; its real move gives up {:.3} hp of the goal, one at random {:.3}", 100.0 * m.n / both, m.made / m.n, m.any / m.n);
        }
    }
    for plan in [Plan::Track, Plan::Explore] {
        let w = &a.1[plan as usize];
        for (x, name) in ["by the nudge", "as really gone"].iter().enumerate() {
            println!("{plan:?}, {:.0} turns played on, {name}: in sight within {ON} ticks {:.1}%, after {:.1} ticks; power pads {:.3}, health pads {:.3} each", w.n, 100.0 * w.seen[x] / w.n, w.ticks[x] / w.seen[x], w.power[x] / w.n, w.health[x] / w.n);
        }
    }
}

/// One turn: what we know, the plan, and by move the danger, what it gives up of the plan and our best shot; then what came.
fn show(e: &Engine, t: &Tables, dir: &str, ask: &str) {
    let f: Vec<&str> = ask.split(':').collect();
    let (tick, i): (usize, usize) = (f[1].parse().unwrap(), f[2].parse().unwrap());
    let r = parse_replay(&std::fs::read_to_string(format!("{dir}/{}.jsonl", f[0])).unwrap()).unwrap();
    let mut u = Unseen::new(t);
    let mut s = r.engine.new_match(r.seed);
    for turn in &r.ticks[..tick] {
        u.told(&View::from_state(e, &s, i));
        e.step(&mut s, &turn.turns);
    }
    let v = View::from_state(e, &s, i);
    u.told(&v);
    let (us, them) = (&s.fighters[i], &s.fighters[1 - i]);
    println!("{} tick {tick}: {} against {}, last seen at tick {:?}", f[0], r.bots[i], r.bots[1 - i], u.seen);
    println!("  we: {} hp at {:?}, step in {}, dash in {}, attacks in {:?}, power for {:?}", us.hp, us.pos, us.cd_move, us.cd_dash, us.cd_attack, v.me.power_ticks_left);
    println!("  pads as we know them: {:?}", v.pickups.iter().map(|p| (p.kind, p.pos, p.ready_in)).collect::<Vec<_>>());
    println!("  it can be on {}", u.likely(8).iter().map(|x| format!("{:?} {:.0}%", x.0, 100.0 * x.2)).collect::<Vec<_>>().join(", "));
    println!("  it really is at {:?} with {} hp, attacks in {:?}", them.pos, them.hp, them.cd_attack);
    let (Some(why), Some((plan, gives)), Some(risk)) = (u.reasons(), u.nudge(), u.risk_hp()) else { return println!("  we can't act") };
    println!("  {plan:?}: {why:?}");
    let shots = u.shots(&u.next(), (us.pos, t.m.waits.iter().position(|w| *w == wait_of(&s, i)).unwrap()));
    let mut moves: Vec<usize> = (0..GOS).filter(|g| risk[*g].is_some()).collect();
    let all = |g: &usize| risk[*g].unwrap() + gives[*g].unwrap();
    moves.sort_by(|a, b| all(a).total_cmp(&all(b)));
    let played = go_of(&r.ticks[tick].turns[i]);
    // (what it really fired in this turn, had we made this move and then stood: nothing it does later counts)
    let costs = |g: usize| {
        let (mut s, hp) = (s, us.hp);
        for k in 0..6 {
            let mut both = [RawTurn::default(); 2];
            if k == 0 {
                (both[i], both[1 - i]) = (turn_of(g), r.ticks[tick].turns[1 - i]);
            }
            if s.result.is_none() {
                e.step(&mut s, &both);
            }
        }
        hp - s.fighters[i].hp
    };
    let mut tiles = vec![0.0f32; t.n];
    u.places().iter().for_each(|(p, _, x)| tiles[t.m.place(t.m.tile_at(*p))] += x);
    println!("  json {}", serde_json::json!({
        "game": f[0], "tick": tick, "bot": r.bots[i], "us": us.pos, "hp": us.hp, "them": them.pos, "their_hp": them.hp, "seen": u.seen, "plan": format!("{plan:?}"),
        "floor": t.m.tiles.iter().map(|x| t.m.tile(*x)).collect::<Vec<_>>(), "chance": tiles, "played": go_name(played),
        "pads": e.map.pads.iter().zip(&u.pads).map(|(p, w)| (format!("{:?}", p.kind), p.pos, *w)).collect::<Vec<_>>(),
        "moves": moves.iter().map(|g| (go_name(*g), t.m.tile(t.m.alone(t.m.tile_at(us.pos), *g)), risk[*g], gives[*g], costs(*g))).collect::<Vec<_>>(),
    }));
    for g in moves {
        let shot = shots[g].map_or(String::new(), |x| format!("; best shot {:?} hits {:.0}%", x.0, 100.0 * x.1));
        println!("    {:<9} danger {:.2} hp, gives up {:.2} hp of the plan{shot}{}", go_name(g), risk[g].unwrap(), gives[g].unwrap(), if g == played { "   <- played" } else { "" });
    }
    for turn in r.ticks[tick..].iter().take(8) {
        let hp = [s.fighters[i].hp, s.fighters[1 - i].hp];
        println!("  tick {}: we {:?} {} {:?}, it {:?} {} {:?}", s.tick, s.fighters[i].pos, go_name(go_of(&turn.turns[i])), turn.turns[i].attack, s.fighters[1 - i].pos, go_name(go_of(&turn.turns[1 - i])), turn.turns[1 - i].attack);
        e.step(&mut s, &turn.turns);
        if hp != [s.fighters[i].hp, s.fighters[1 - i].hp] {
            println!("      hp now {} and {}", s.fighters[i].hp, s.fighters[1 - i].hp);
        }
    }
}

/// Plays on with fighter `i` going by the nudge (`by`) or as it went, the other as it went. Nobody attacks when we go by the nudge.
fn on(e: &Engine, mut s: State, i: usize, turns: &[[victris_engine::RawTurn; 2]], mut by: Option<Unseen>, way: usize, w: &mut Went) {
    for (k, turn) in turns.iter().enumerate() {
        let v = View::from_state(e, &s, i);
        if k > 0 {
            if v.enemy.is_some() {
                w.seen[way] += 1.0;
                w.ticks[way] += k as f64;
                return;
            }
            if let Some(b) = by.as_mut() {
                b.told(&v);
            }
        }
        let mut turn = *turn;
        if let Some(b) = &by {
            let go = b.nudge().and_then(|x| (0..GOS).filter(|g| x.1[*g].is_some()).min_by(|a, b| x.1[*a].unwrap().total_cmp(&x.1[*b].unwrap()))).filter(|_| s.fighters[i].state == FState::Idle).unwrap_or(0);
            turn[i] = turn_of(go);
        }
        let before = s;
        e.step(&mut s, &turn);
        for (p, d) in e.map.pads.iter().enumerate() {
            if before.pads[p].available && !s.pads[p].available && s.fighters[i].pos == d.pos {
                *(if d.kind == PadKind::Power { &mut w.power[way] } else { &mut w.health[way] }) += 1.0;
            }
        }
        if s.result.is_some() {
            return;
        }
    }
}
