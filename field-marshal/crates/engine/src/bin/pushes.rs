//! Wall pushes in recorded games, on the movement map.
//!
//! pushes LIST DIR [--ahead N] > OUT
//!
//! LIST has one game a line: id, the seat (0 or 1) of the fighter we follow, the other's name.
//! For every turn and both fighters as the one who could be pushed, the position is
//! - S safe: it has a move that surely keeps it out of a wall push for N ticks (default 40),
//! - L lost: the other can force a wall push whatever it does,
//! - G a guess: neither,
//! - O not on the map: one of the two is slowed by frost or stunned,
//!
//! with the wait the other's push really has at that turn, and feet only. One line a game: the
//! turns by label, and every wall push that landed with the labels of the turns up to it.

use serde_json::json;
use victris_engine::events::Event;
use victris_engine::geom::{add, chebyshev, octant, DIR_VEC};
use victris_engine::movemap::{wait_of, Layer, MoveMap};
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::rules::AttackKind;
use victris_engine::turn::DirIn;
use victris_engine::{Engine, RawTurn};

struct Labels {
    m: MoveMap,
    slam: Layer,
    /// by the wait of the push: the positions the pusher can force one from (pusher first), and
    /// those the other surely stays out from (the pushed one first), before the turn
    lost: Vec<Layer>,
    safe: Vec<Layer>,
    /// the safe ones a turn that starts with the push ready has to end in
    safe_after: Layer,
}

impl Labels {
    fn new(e: &Engine, ahead: usize) -> Labels {
        let m = MoveMap::new(e, |_| true);
        let (tiles, cooldown) = e.rules.attacks.iter().find_map(|a| match a.kind {
            AttackKind::Burst { push } => Some((push, a.cooldown)),
            _ => None,
        }).unwrap();
        let slam = m.layer(|a, b, _, wb| {
            let (d, mut p) = (octant(a, b).unwrap(), b);
            chebyshev(a, b) == 1 && wb.held == 0 && (0..tiles).any(|_| {
                let hit = e.map.step_blocked(p, d);
                p = add(p, DIR_VEC[d as usize]);
                hit
            })
        });
        let clear = m.outside(&m.swapped(&slam));
        let (mut force, mut out) = (slam.clone(), clear.clone());
        for _ in 0..ahead {
            force = m.back(Some(&slam), None, &force);
            out = m.back(None, Some(&clear), &out);
        }
        let (mut lost, mut safe) = (vec![m.back(None, None, &force)], vec![m.back(None, None, &out)]);
        for p in 0..cooldown as usize {
            lost.push(m.back(None, None, &lost[p]));
            safe.push(m.back(None, None, &safe[p]));
        }
        Labels { m, slam, lost, safe, safe_after: out }
    }
}

fn go_of(t: &RawTurn) -> usize {
    match (t.mv, t.dash) {
        (DirIn::Dir(d), DirIn::None) => 1 + d as usize,
        (DirIn::None, DirIn::Dir(d)) => 9 + d as usize,
        _ => 0,
    }
}

/// One fighter's game as the one who could be pushed, a letter a turn.
#[derive(Default)]
struct Side {
    label: Vec<u8>,
    /// from a safe position: s it played a move that surely stays safe, u it did not; - else
    played: Vec<u8>,
    /// y it saw the other as the turn began, n it did not
    seen: Vec<u8>,
    gap: Vec<i32>,
    push: Vec<i32>,
    /// (tick, hp lost by the push and the wall)
    slams: Vec<(usize, i32)>,
    /// ticks in which it was knocked back
    knocked: Vec<usize>,
}

fn game(l: &Labels, text: &str) -> Result<([Side; 2], usize), String> {
    let r = parse_replay(text)?;
    let (e, m) = (&r.engine, &l.m);
    if !e.map.floor_tiles().map(|p| m.tile_at(p)).eq(m.tiles.iter().copied()) {
        return Err("another map".into());
    }
    let burst = e.rules.attacks.iter().position(|a| a.is_burst()).unwrap();
    let mut s = e.new_match(r.seed);
    let mut sides = [Side::default(), Side::default()];
    let mut events = Vec::new();
    let mut odd = 0;
    for t in &r.ticks {
        if s.result.is_some() {
            break;
        }
        let at = [m.tile_at(s.fighters[0].pos), m.tile_at(s.fighters[1].pos)];
        let w = [0, 1].map(|i| m.waits.iter().position(|w| *w == wait_of(&s, i)));
        // a step or dash the engine refuses is no move
        let go = [0, 1].map(|i| w[i].map_or(0, |wi| Some(go_of(&t.turns[i])).filter(|g| m.may(at[i], wi, *g).is_some()).unwrap_or(0)));
        for v in 0..2 {
            let (o, x) = (1 - v, &mut sides[v]);
            let p = s.fighters[o].cd_attack[burst];
            let (mut label, mut played) = (b'O', b'-');
            if let (Some(wv), Some(wo)) = (w[v], w[o]) {
                label = b'G';
                if m.has(&l.lost[p as usize], at[o], at[v], wo, wv) {
                    label = b'L';
                } else if m.has(&l.safe[p as usize], at[v], at[o], wv, wo) {
                    label = b'S';
                    let after = if p == 0 { &l.safe_after } else { &l.safe[p as usize - 1] };
                    let sure = m.choices(after, at[v], at[o], wv, wo).any(|c| c.go == go[v] && c.escapes == 0);
                    played = if sure { b's' } else { b'u' };
                }
            }
            x.label.push(label);
            x.played.push(played);
            x.seen.push(if can_see(&e.rules, &e.map, s.fighters[v].pos, s.fighters[o].pos) { b'y' } else { b'n' });
            x.gap.push(chebyshev(s.fighters[0].pos, s.fighters[1].pos));
            x.push.push(p);
        }
        let hp = [s.fighters[0].hp, s.fighters[1].hp];
        e.step_events(&mut s, &t.turns, &mut events);
        for ev in &events {
            match ev {
                Event::WallSlam { target, damage, .. } => {
                    let v = *target as usize - 1;
                    let push: i32 = events.iter().map(|x| match x {
                        Event::Hit { target: t, attack, damage, .. } if t == target && *attack as usize == burst => *damage,
                        _ => 0,
                    }).sum();
                    debug_assert!(hp[v] - s.fighters[v].hp >= *damage);
                    let tick = sides[v].label.len() - 1;
                    sides[v].slams.push((tick, push + damage));
                    // the map has to see this tick end in a spot it calls a wall push
                    if let (Some(wv), Some(wo)) = (w[v], w[1 - v]) {
                        let (a, b) = m.after(at[1 - v], at[v], go[1 - v], go[v]);
                        odd += !m.has(&l.slam, a, b, m.may(at[1 - v], wo, go[1 - v]).unwrap(), m.may(at[v], wv, go[v]).unwrap()) as usize;
                    }
                }
                Event::Knockback { target, .. } => {
                    let v = *target as usize - 1;
                    let tick = sides[v].label.len() - 1;
                    sides[v].knocked.push(tick);
                }
                _ => {}
            }
        }
        if t.hash.as_ref().is_some_and(|h| s.result.is_some() && *h != e.state_hash(&s)) {
            return Err("ends differently in this engine".into());
        }
    }
    Ok((sides, odd))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (list, dir) = (std::fs::read_to_string(&args[0]).unwrap(), &args[1]);
    let ahead = args.iter().position(|a| a == "--ahead").map_or(40, |i| args[i + 1].parse().unwrap());
    let l = Labels::new(&Engine::shipped("columns-21"), ahead);
    let games: Vec<&str> = list.lines().collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |x| x.get()) {
            sc.spawn(|| loop {
                let Some(line) = games.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { return };
                let f: Vec<&str> = line.split('\t').collect();
                let us: usize = f[1].parse().unwrap();
                let out = match std::fs::read_to_string(format!("{dir}/{}.jsonl", f[0])).map_err(|e| e.to_string()).and_then(|t| game(&l, &t)) {
                    Err(why) => json!({ "id": f[0], "other": f[2], "failed": why }),
                    Ok((sides, odd)) => {
                        let side = |x: &Side| {
                            let s = |v: &[u8]| String::from_utf8_lossy(v).into_owned();
                            json!({ "label": s(&x.label), "played": s(&x.played), "seen": s(&x.seen), "gap": x.gap, "push": x.push, "slams": x.slams, "knocked": x.knocked })
                        };
                        json!({ "id": f[0], "other": f[2], "us": side(&sides[us]), "them": side(&sides[1 - us]), "odd": odd })
                    }
                };
                println!("{out}");
            });
        }
    });
}
