//! Setups within reach in recorded games, and whether they were taken.
//!
//! reach LIST DIR [--ticks N] > OUT
//!
//! LIST has one game a line: id, the seat (0 or 1) of the fighter we follow, the other's name.
//! For every turn and both fighters the searcher (`victris_engine::searcher`) gives every way to
//! a wall push within N ticks (default 8), with the wait the push really has. One line a game;
//! per side:
//! - `turns`: the turns in which some way was found: [tick, wait of the push, saw the other,
//!   hp ahead, the move played, its attack (number in the rules, -1 none), the other's move, ways], a way =
//!   [move, ticks, escapes, replies, 1 if the other's real move of this turn let it through,
//!   hp lead won in this turn if the move is played with the push against the other's real turn
//!   (1 tick only, else null)]. Of the ways the best is given for each number of ticks, or all
//!   with 1 tick.
//! - `lead`: hp ahead before every turn,
//! - `slams`: [tick, hp it took] of every wall push that landed,
//! - `off`: turns in which one of the two was slowed or stunned, which the map does not hold.

use serde_json::json;
use victris_engine::events::Event;
use victris_engine::movemap::{turn_of, wait_of, MoveMap};
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::searcher::{Pushes, Spot};
use victris_engine::state::State;
use victris_engine::stayout::go_of;
use victris_engine::turn::{AttackIn, TargetIn};
use victris_engine::Engine;

#[derive(Default)]
struct Side {
    turns: Vec<serde_json::Value>,
    slams: Vec<(usize, i32)>,
    lead: Vec<i32>,
}

fn game(m: &MoveMap, p: &Pushes, text: &str) -> Result<([Side; 2], usize, usize), String> {
    let r = parse_replay(text)?;
    let e = &r.engine;
    if !e.map.floor_tiles().map(|p| m.tile_at(p)).eq(m.tiles.iter().copied()) {
        return Err("another map".into());
    }
    let burst = e.rules.attacks.iter().position(|a| a.is_burst()).unwrap();
    let mut s = e.new_match(r.seed);
    let mut sides = [Side::default(), Side::default()];
    let mut events = Vec::new();
    let (mut off, mut tick) = (0, 0);
    for t in &r.ticks {
        if s.result.is_some() {
            break;
        }
        let at = [m.tile_at(s.fighters[0].pos), m.tile_at(s.fighters[1].pos)];
        let w = [0, 1].map(|i| m.waits.iter().position(|w| *w == wait_of(&s, i)));
        // a step or dash the engine refuses is no move
        let go = [0, 1].map(|i| w[i].map_or(0, |wi| Some(go_of(&t.turns[i])).filter(|g| m.may(at[i], wi, *g).is_some()).unwrap_or(0)));
        off += w.iter().any(|x| x.is_none()) as usize;
        let lead = |s: &State, v: usize| s.fighters[v].hp - s.fighters[1 - v].hp;
        for v in 0..2 {
            let o = 1 - v;
            sides[v].lead.push(lead(&s, v));
            let (Some(wv), Some(wo)) = (w[v], w[o]) else { continue };
            let wait = s.fighters[v].cd_attack[burst];
            let spot = Spot { tiles: [at[v], at[o]], waits: [wv, wo] };
            let mut ways = p.ways(m, spot, wait);
            // the best for each number of ticks, and everything that can be done now
            ways.sort_by_key(|x| (x.ticks, x.escapes, x.go));
            let mut last = 0;
            ways.retain(|x| x.ticks == 1 || std::mem::replace(&mut last, x.ticks) != x.ticks);
            if ways.is_empty() {
                continue;
            }
            let ways: Vec<_> = ways
                .iter()
                .map(|x| {
                    let (a, b) = m.after(at[v], at[o], x.go, go[o]);
                    let through = m.has(p.after(wait, x.ticks), a, b, m.may(at[v], wv, x.go).unwrap(), m.may(at[o], wo, go[o]).unwrap());
                    let won = (x.ticks == 1).then(|| {
                        let mut n = s;
                        let mut both = t.turns;
                        both[v] = turn_of(x.go);
                        both[v].attack = AttackIn::Named { attack: burst as u8, target: TargetIn::Missing };
                        e.step(&mut n, &both);
                        lead(&n, v) - lead(&s, v)
                    });
                    json!([x.go, x.ticks, x.escapes, x.replies, through as u8, won])
                })
                .collect();
            let attack = if let AttackIn::Named { attack, .. } = t.turns[v].attack { attack as i32 } else { -1 };
            let sees = can_see(&e.rules, &e.map, s.fighters[v].pos, s.fighters[o].pos) as u8;
            sides[v].turns.push(json!([tick, wait, sees, lead(&s, v), go[v], attack, go[o], ways]));
        }
        e.step_events(&mut s, &t.turns, &mut events);
        for ev in &events {
            if let Event::WallSlam { attacker, target, damage } = ev {
                let push: i32 = events.iter().map(|x| match x {
                    Event::Hit { target: t, attack, damage, .. } if t == target && *attack as usize == burst => *damage,
                    _ => 0,
                }).sum();
                sides[*attacker as usize - 1].slams.push((tick, push + damage));
            }
        }
        if t.hash.as_ref().is_some_and(|h| s.result.is_some() && *h != e.state_hash(&s)) {
            return Err("ends differently in this engine".into());
        }
        tick += 1;
    }
    Ok((sides, off, tick))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (list, dir) = (std::fs::read_to_string(&args[0]).unwrap(), &args[1]);
    let ticks = args.iter().position(|a| a == "--ticks").map_or(8, |i| args[i + 1].parse().unwrap());
    let e = Engine::shipped("columns-21");
    let m = MoveMap::new(&e, |_| true);
    let p = Pushes::new(&e, &m, ticks);
    let games: Vec<&str> = list.lines().collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |x| x.get()) {
            sc.spawn(|| loop {
                let Some(line) = games.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { return };
                let f: Vec<&str> = line.split('\t').collect();
                let us: usize = f[1].parse().unwrap();
                let out = match std::fs::read_to_string(format!("{dir}/{}.jsonl", f[0])).map_err(|e| e.to_string()).and_then(|t| game(&m, &p, &t)) {
                    Err(why) => json!({ "id": f[0], "other": f[2], "failed": why }),
                    Ok((sides, off, ticks)) => {
                        let side = |x: &Side| json!({ "turns": x.turns, "slams": x.slams, "lead": x.lead });
                        json!({ "id": f[0], "other": f[2], "ticks": ticks, "off": off, "us": side(&sides[us]), "them": side(&sides[1 - us]) })
                    }
                };
                println!("{out}");
            });
        }
    });
}
