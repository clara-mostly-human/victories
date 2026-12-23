//! Wall pushes in recorded games, on the movement map.
//!
//! pushes LIST DIR [--ahead N] > OUT
//!
//! LIST has one game a line: id, the seat (0 or 1) of the fighter we follow, the other's name.
//! For every turn and both fighters as the one who could be pushed, the position is
//! - S safe: it has a move that surely keeps it out of a wall push for N ticks (default: for good),
//! - L lost: the other can force a wall push whatever it does,
//! - G a guess: neither,
//! - O not on the map: one of the two is slowed by frost or stunned,
//!
//! with the wait the other's push really has at that turn, and feet only. One line a game: the
//! turns by label, and every wall push that landed with the labels of the turns up to it.
//!
//! --moves 1: also, for every turn, the moves that surely stay out (`stayout`, bits, -1 where it is
//! not to be said) and the ones there are; and the answer of `stayout` is held against the labels.

use serde_json::json;
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::map::PadKind;
use victris_engine::movemap::wait_of;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::rules::AttackKind;
use victris_engine::stayout::{go_of, Labels, StayOut};
use victris_engine::Engine;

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
    /// (--moves) the sure moves and all it had, as bits
    sure: Vec<[i64; 2]>,
    /// hp it lost to shots, frost, pushes, walls and the zone
    took: [i32; 5],
    /// health pads and power-ups taken, and the hp it got from the first
    pads: [i32; 2],
    healed: i32,
    /// (--moves) of the other's replies to the go it played: all, those that leave it lost, and a guess
    risk: Vec<[u32; 3]>,
}

fn game(l: &Labels, stay: Option<&StayOut>, text: &str) -> Result<([Side; 2], usize), String> {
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
            if let Some(stay) = stay {
                let sure = stay.sure(&s, v);
                if label != b'O' && s.fighters[v].state == victris_engine::FState::Idle {
                    let bits = sure.expect("on the map");
                    assert_eq!(bits != 0, label == b'S', "tick {}", s.tick);
                    assert!(label != b'S' || (bits >> go[v] & 1 != 0) == (played == b's'), "tick {}", s.tick);
                }
                let at = |i: usize| Some((m.tile_at(s.fighters[i].pos), w[i]?));
                x.risk.push(at(v).zip(at(o)).and_then(|(a, b)| l.replies(p as usize, a, b, go[v])).unwrap_or_default());
                x.sure.push([sure.map_or(-1, i64::from), stay.may(&s, v).map_or(-1, i64::from)]);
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
            let (who, kind, lost) = match ev {
                Event::Hit { target, attack, damage, .. } => (*target, match e.rules.attacks[*attack as usize].kind {
                    AttackKind::Projectile { .. } => 0,
                    AttackKind::Area { .. } => 1,
                    AttackKind::Burst { .. } => 2,
                }, *damage),
                Event::WallSlam { target, damage, .. } => (*target, 3, *damage),
                Event::ZoneDamage { fighter, damage } => (*fighter, 4, *damage),
                _ => (1, 0, 0),
            };
            sides[who as usize - 1].took[kind] += lost;
            match ev {
                Event::Pickup { fighter, kind, .. } => {
                    let x = &mut sides[*fighter as usize - 1];
                    x.pads[(*kind != PadKind::Health) as usize] += 1;
                }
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
        // (whatever it has beyond the hits of the tick came from a pad)
        for v in 0..2 {
            let lost: i32 = events.iter().map(|x| match x {
                Event::Hit { target, damage, .. } | Event::WallSlam { target, damage, .. } if *target as usize == v + 1 => *damage,
                Event::ZoneDamage { fighter, damage } if *fighter as usize == v + 1 => *damage,
                Event::Collision { fighters, damage, .. } if fighters.contains(&(v as u8 + 1)) => *damage,
                _ => 0,
            }).sum();
            sides[v].healed += (s.fighters[v].hp - hp[v] + lost).max(0) * events.iter().any(|x| matches!(x, Event::Pickup { fighter, kind: PadKind::Health, .. } if *fighter as usize == v + 1)) as i32;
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
    let ahead = args.iter().position(|a| a == "--ahead").map_or(usize::MAX, |i| args[i + 1].parse().unwrap());
    let l = Labels::new(&Engine::shipped("columns-21"), ahead);
    let stay = args.iter().any(|a| a == "--moves").then(|| StayOut::new(&Engine::shipped("columns-21")).unwrap());
    let games: Vec<&str> = list.lines().collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |x| x.get()) {
            sc.spawn(|| loop {
                let Some(line) = games.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { return };
                let f: Vec<&str> = line.split('\t').collect();
                let us: usize = f[1].parse().unwrap();
                let out = match std::fs::read_to_string(format!("{dir}/{}.jsonl", f[0])).map_err(|e| e.to_string()).and_then(|t| game(&l, stay.as_ref(), &t)) {
                    Err(why) => json!({ "id": f[0], "other": f[2], "failed": why }),
                    Ok((sides, odd)) => {
                        let side = |x: &Side| {
                            let s = |v: &[u8]| String::from_utf8_lossy(v).into_owned();
                            json!({ "label": s(&x.label), "played": s(&x.played), "seen": s(&x.seen), "gap": x.gap, "push": x.push, "slams": x.slams, "took": x.took, "pads": x.pads, "healed": x.healed, "knocked": x.knocked, "sure": x.sure, "risk": x.risk })
                        };
                        json!({ "id": f[0], "other": f[2], "us": side(&sides[us]), "them": side(&sides[1 - us]), "odd": odd })
                    }
                };
                println!("{out}");
            });
        }
    });
}
