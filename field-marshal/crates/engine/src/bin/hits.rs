//! Shots and frost that hit in recorded games, on the movement map.
//!
//! hits LIST DIR [--ahead N] > OUT      one line a game
//! hits --count                         how many positions are safe, lost and a guess, by ticks ahead
//!
//! LIST has one game a line: id, the seat (0 or 1) of the fighter we follow, the other's name.
//! For every turn and both fighters as the one who could be hit: S it has a go after which no shot fired
//! in this turn hits it, L there is a shot that hits whatever it does, G a guess (see `dangers`).
//! Every hit has beside it
//! - `flight`: the turns from the launch on, S it could still get out of the way of this one, L not,
//! - `back` (shots): the turn of the launch and those before it: could it make sure then that no shot is
//!   launched at it up to and with that turn that hits? s yes and it played so, u yes and it played
//!   something else, G no, O not on the map (one of the two slowed or stunned).

use serde_json::{json, Value};
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::movemap::dangers::{Dodge, Labels, Threat, Ways};
use victris_engine::movemap::{wait_of, MoveMap};
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::turn::DirIn;
use victris_engine::{Engine, FState, RawTurn, State};

const WEAPONS: [&str; 2] = ["gun", "frost"];

fn go_of(t: &RawTurn) -> usize {
    match (t.mv, t.dash) {
        (DirIn::Dir(d), DirIn::None) => 1 + d as usize,
        (DirIn::None, DirIn::Dir(d)) => 9 + d as usize,
        _ => 0,
    }
}

/// One fighter's game as the one who could be hit, a letter a turn; by weapon.
#[derive(Default)]
struct Side {
    label: Vec<u8>,
    /// from S: s it played a go that is sure, u it did not; - else
    played: Vec<u8>,
    /// the wait of the other's gun and frost
    wait: [Vec<i32>; 2],
    /// y it saw the other as the turn began, n it did not
    seen: Vec<u8>,
    gap: Vec<i32>,
    step: Vec<i32>,
    dash: Vec<i32>,
    /// f free, s stunned or held after a dash, w slowed (a step wait no step alone gives)
    state: Vec<u8>,
    knocked: Vec<usize>,
    hits: Vec<Value>,
    /// hp lost, by gun, frost, push, wall or bodies, zone
    lost: [i32; 5],
}

fn text(v: &[u8]) -> String {
    String::from_utf8_lossy(v).into_owned()
}

/// The turns from the one after the launch up to the hit: can `v` still get out of the way of `of`?
fn in_flight(d: &Dodge, turns: &[State], v: usize, from: usize, hit: usize, of: impl Fn(&State) -> Threat) -> (String, String) {
    let out: Vec<bool> = (from + 1..=hit).map(|t| d.gets_out(&turns[t].fighters[v], t as i32, &of(&turns[t]))).collect();
    let played = |i: usize| if !out[i] { b'-' } else if out.get(i + 1) == Some(&true) { b's' } else { b'u' };
    (text(&out.iter().map(|x| if *x { b'S' } else { b'L' }).collect::<Vec<_>>()), text(&(0..out.len()).map(played).collect::<Vec<_>>()))
}

fn game(d: &Dodge, shots: &Ways, l: &Labels, ahead: usize, replay: &str) -> Result<([Side; 2], usize), String> {
    let r = parse_replay(replay)?;
    let (e, m) = (&r.engine, d.m);
    if !e.map.floor_tiles().map(|p| m.tile_at(p)).eq(m.tiles.iter().copied()) {
        return Err("another map".into());
    }
    let weapon = [d.gun, d.frost];
    let burst = e.rules.attacks.iter().position(|a| a.is_burst()).unwrap();
    let mut s = e.new_match(r.seed);
    let (mut sides, mut events, mut turns) = ([Side::default(), Side::default()], Vec::new(), Vec::new());
    // hits by a shot fired in a turn with a sure go: only a push into its way can do that
    let mut odd = 0;
    // of the turns before: at, waits, goes
    let mut spots = Vec::new();
    for t in &r.ticks {
        if s.result.is_some() {
            break;
        }
        let now = s.tick as usize;
        turns.push(s);
        let at = [m.tile_at(s.fighters[0].pos), m.tile_at(s.fighters[1].pos)];
        let w = [0, 1].map(|i| m.waits.iter().position(|w| *w == wait_of(&s, i)));
        // a step or dash the engine refuses is no move
        let done = |s: &State, i: usize, t: &RawTurn| {
            let (f, go) = (&s.fighters[i], go_of(t));
            let may = f.state == FState::Idle && match go {
                0 => true,
                1..=8 => f.cd_move == 0 && !e.map.step_blocked(f.pos, go as u8 - 1),
                _ => f.cd_dash == 0,
            };
            if may { go } else { 0 }
        };
        let go = [0, 1].map(|i| done(&s, i, &t.turns[i]));
        spots.push((at, w, go));
        for v in 0..2 {
            let (o, x) = (1 - v, &mut sides[v]);
            let (label, sure) = d.turn(shots, &s, v);
            x.label.push(label);
            x.played.push(if label != b'S' { b'-' } else if sure[done(&s, v, &t.turns[v])] { b's' } else { b'u' });
            (0..2).for_each(|k| x.wait[k].push(s.fighters[o].cd_attack[weapon[k]]));
            let f = &s.fighters[v];
            x.seen.push(if can_see(&e.rules, &e.map, f.pos, s.fighters[o].pos) { b'y' } else { b'n' });
            x.gap.push(chebyshev(f.pos, s.fighters[o].pos));
            x.step.push(f.cd_move);
            x.dash.push(f.cd_dash);
            x.state.push(if f.state != FState::Idle { b's' } else if f.cd_move >= e.rules.move_cooldown { b'w' } else { b'f' });
        }
        let before = s;
        e.step_events(&mut s, &t.turns, &mut events);
        for ev in &events {
            match ev {
                Event::Hit { target, attack, damage, ricochet, .. } => {
                    let v = *target as usize - 1;
                    let a = *attack as usize;
                    let Some(k) = weapon.iter().position(|w| *w == a) else {
                        sides[v].lost[2] += damage;
                        debug_assert_eq!(a, burst);
                        continue;
                    };
                    sides[v].lost[k] += damage;
                    // the one that hit: in the air before this tick, or fired in it
                    let ids: Vec<u32> = if k == 0 {
                        events.iter().filter_map(|x| match x {
                            Event::ProjectileEnd { projectile, reason: "hit", .. } => Some(*projectile),
                            _ => None,
                        }).collect()
                    } else {
                        before.areas().iter().filter(|a| a.owner as usize != v && a.explodes_tick as usize == now).map(|a| a.id).collect()
                    };
                    let mine = |s: &State, id: u32| s.projectiles().iter().any(|p| p.id == id && p.owner as usize != v) || s.areas().iter().any(|a| a.id == id);
                    let known = ids.iter().copied().find(|id| mine(&before, *id));
                    let from = known.map_or(now, |id| (0..=now).rev().take_while(|t| mine(&turns[*t], id)).last().unwrap() - 1);
                    // (its hits, and all that slows)
                    let one = |s: &State| {
                        let shots = s.projectiles().iter().filter(|p| Some(p.id) == known).map(|p| d.shot(p));
                        shots.chain(s.areas().iter().filter(|a| Some(a.id) == known).map(|a| d.blast(a, s.tick))).chain([d.slowing(s, v)]).fold(Threat::default(), |t, x| t.with(&x))
                    };
                    let saw = |s: &State| {
                        let me = s.fighters[v].pos;
                        let at = s.projectiles().iter().filter(|p| Some(p.id) == known).map(|p| p.pos).chain(s.areas().iter().filter(|a| Some(a.id) == known).map(|a| a.pos)).next();
                        if at.is_some_and(|p| can_see(&e.rules, &e.map, me, p)) { b'y' } else { b'n' }
                    };
                    let (alone, alone_played) = in_flight(d, &turns, v, from, now, one);
                    let (all, all_played) = in_flight(d, &turns, v, from, now, |s| d.in_the_air(s, v));
                    let x = &mut sides[v];
                    odd += (k == 0 && x.played[from] == b's' && (from == now || alone.starts_with('L'))) as usize;
                    let back = |n: usize| {
                        let ((at, w, go), o) = (&spots[from - n], 1 - v);
                        let (Some(wv), Some(wo)) = (w[v], w[o]) else { return b'O' };
                        let p = x.wait[0][from - n] as usize;
                        if l.safe(n + 1, p).is_some_and(|l| !m.has(l, at[v], at[o], wv, wo)) {
                            return b'G';
                        }
                        let sure = l.ends(n + 1, p).is_none_or(|l| m.choices(l, at[v], at[o], wv, wo).any(|c| c.go == go[v] && c.escapes == 0));
                        if sure { b's' } else { b'u' }
                    };
                    let mut before = vec![if x.label[from] == b'S' { x.played[from] } else { x.label[from] }];
                    before.extend((1..ahead.min(from + 1)).map(back));
                    x.hits.push(json!({ "weapon": WEAPONS[k], "tick": now, "from": from, "hp": damage, "bounced": ricochet, "flight": alone, "flight_played": alone_played, "all": all,
                        "all_played": all_played, "saw_it": text(&turns[from + 1..].iter().map(saw).collect::<Vec<_>>()), "back": if k == 0 { text(&before) } else { String::new() } }));
                }
                Event::WallSlam { target, damage, .. } => sides[*target as usize - 1].lost[3] += damage,
                Event::Collision { fighters, damage, .. } => fighters.iter().for_each(|f| sides[*f as usize - 1].lost[3] += damage),
                Event::ZoneDamage { fighter, damage } => sides[*fighter as usize - 1].lost[4] += damage,
                Event::Knockback { target, .. } => sides[*target as usize - 1].knocked.push(now),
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
    let e = Engine::shipped("columns-21");
    let m = MoveMap::new(&e, |_| true);
    let d = Dodge::new(&e, &m);
    let start = std::time::Instant::now();
    let ways = [d.shots(), d.blasts()];
    eprintln!("all aims {:.1} s", start.elapsed().as_secs_f64());
    let labels = |k: usize, ahead: usize| d.labels(&ways[k], e.rules.attacks[[d.gun, d.frost][k]].cooldown, ahead);
    if args[0] == "--count" {
        let all = m.count(&m.outside(&m.none())) as f64;
        for (k, most) in [(0, 40), (1, 2)] {
            let l = labels(k, most);
            for ahead in [1, 2, 3, 6, 12, 40].into_iter().filter(|a| *a <= most) {
                println!("{} ready now, surely out of its way for {ahead} ticks: {:.2}%", WEAPONS[k], 100.0 * m.count(l.safe(ahead, 0).unwrap()) as f64 / all);
            }
            println!("{} ready now, it can force a hit: {:.2}%", WEAPONS[k], 100.0 * m.count(l.lost(0)) as f64 / all);
        }
        return;
    }
    let (list, dir) = (std::fs::read_to_string(&args[0]).unwrap(), &args[1]);
    let ahead = args.iter().position(|a| a == "--ahead").map_or(12, |i| args[i + 1].parse().unwrap());
    let l = labels(0, ahead);
    eprintln!("labels {:.1} s", start.elapsed().as_secs_f64());
    let games: Vec<&str> = list.lines().collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |x| x.get()) {
            sc.spawn(|| loop {
                let Some(line) = games.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { return };
                let f: Vec<&str> = line.split('\t').collect();
                let us: usize = f[1].parse().unwrap();
                let out = match std::fs::read_to_string(format!("{dir}/{}.jsonl", f[0])).map_err(|e| e.to_string()).and_then(|t| game(&d, &ways[0], &l, ahead, &t)) {
                    Err(why) => json!({ "id": f[0], "other": f[2], "failed": why }),
                    Ok((sides, odd)) => {
                        let side = |x: &Side| {
                            json!({ "label": text(&x.label), "played": text(&x.played), "gun": x.wait[0], "frost": x.wait[1], "seen": text(&x.seen), "gap": x.gap, "step": x.step, "dash": x.dash, "state": text(&x.state), "knocked": x.knocked, "hits": x.hits, "lost": x.lost })
                        };
                        json!({ "id": f[0], "other": f[2], "us": side(&sides[us]), "them": side(&sides[1 - us]), "odd": odd })
                    }
                };
                println!("{out}");
            });
        }
    });
}
