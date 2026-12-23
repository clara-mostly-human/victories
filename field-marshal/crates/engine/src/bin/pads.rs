//! The pads in recorded games: what each side took, and what it could have walked to.
//!
//! pads LIST DIR [--power] > OUT      LIST has one game a line: id, the seat (0 or 1) of the fighter we follow, the
//!                                    other's name
//!
//! One line a game: `us` the fighter we follow, `them` the other one. For both and every turn: `hp`, and for each health
//! pad (power pad, with --power) with something on it, in how many turns it can take it whatever the other does (0: not
//! within 14, -1: one of the two is slowed or stunned, or the pad is empty or outside the zone by then),
//! - `feet`: with nothing but the movement of both,
//! - `gun`: every turn on the way ends where a shot fired in that turn can still be dodged, with the wait the other's
//!   gun really has,
//! - `both`: the same, and where a push of that turn drives it into no wall, as if the other's push was always ready.
//!
//! `picks`: every pad taken: `t`, `side` (0 us), `pad`, `kind`, `healed` hp, and of the one that did not take it `apart`:
//! how many tiles away it stood, `saw`: it had the pad in sight as the turn began, `still`: for how many turns it had
//! stood on its tile. `lost`: hp each side lost in all, `powered`: hp each lost in hits with the other's power on, and
//! `extra`: what of it the power added.
//!
//! pads LIST DIR --fills [--power] > OUT      who will be first to a pad, from 20 turns before something comes on it
//!
//! `fills`: every time that happens, or would have: `pad`, `t`, `by`: the side that took it (null: nobody), and for the
//! turns from 20 before it up to `t` the tiles of both and one letter a side, movement only:
//! - W it can make sure of being first, L the other can,
//! - H it can make sure that at the fill the other is not sure of being first,
//! - G none of these, O one of the two is off the movement map: slowed or stunned.
//!
//! `given`: the turns in which a side had W and no longer has it in the next: `side`, `left` turns to the fill, `kept`:
//! how many of its moves would have kept it, `safe`: how many of these no shot of that turn could have hit, `slowed`:
//! it is slowed or stunned after it, `hp` of both as the turn began.

use serde_json::{json, Value};
use victris_engine::events::Event;
use victris_engine::geom::{add, chebyshev, octant, P, DIR_VEC};
use victris_engine::map::PadKind;
use victris_engine::movemap::dangers::{Dodge, Ways};
use victris_engine::movemap::races::{walks, Race, Walks};
use victris_engine::movemap::{wait_of, MoveMap};
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::rules::AttackKind;
use victris_engine::state::NO_BUFF;
use victris_engine::step::zone_radius_at;
use victris_engine::{Engine, State};

const AHEAD: usize = 14;
const BEFORE: usize = 20;

/// A move seen with the map turned top to bottom.
fn upside_down(go: usize) -> usize {
    let n = DIR_VEC.len();
    if go == 0 {
        return 0;
    }
    let d = DIR_VEC[(go - 1) % n];
    (go - 1) / n * n + 1 + DIR_VEC.iter().position(|x| *x == [d[0], -d[1]]).unwrap()
}

/// Every fill of a pad of this kind in a recorded game.
fn fills(d: &Dodge, shots: &Ways, m: &MoveMap, pads: &[(usize, P)], race: &Race, replay: &str, us: usize) -> Result<Value, String> {
    let r = parse_replay(replay)?;
    let e = &r.engine;
    if !e.map.floor_tiles().map(|p| m.tile_at(p)).eq(m.tiles.iter().copied()) {
        return Err("another map".into());
    }
    let mut s = e.new_match(r.seed);
    let (mut turns, mut events, mut took) = (vec![s], Vec::new(), Vec::new());
    for t in &r.ticks {
        if s.result.is_some() {
            break;
        }
        let tick = s.tick as usize;
        e.step_events(&mut s, &t.turns, &mut events);
        took.extend(events.iter().filter_map(|x| if let Event::Pickup { fighter, pad, .. } = x { Some((*pad as usize - 1, tick, *fighter as usize - 1)) } else { None }));
        turns.push(s);
    }
    let mut out = Vec::new();
    for (pad, at) in pads {
        let seen = |p: P| m.tile_at(if *at == pads[0].1 { p } else { [p[0], e.map.h - 1 - p[1]] });
        for t in (1..turns.len()).filter(|t| turns[*t].pads[*pad].available && !turns[t - 1].pads[*pad].available) {
            let letter = |s: &State, i: usize, left: usize| {
                let waits = [i, 1 - i].map(|x| m.waits.iter().position(|w| *w == wait_of(s, x)));
                let [Some(wa), Some(wb)] = waits else { return 'O' };
                let (a, b) = (seen(s.fighters[i].pos), seen(s.fighters[1 - i].pos));
                match () {
                    _ if m.has(&race.sure[left], a, b, wa, wb) => 'W',
                    _ if m.has(&race.sure[left], b, a, wb, wa) => 'L',
                    _ if m.has(&race.hold[left], a, b, wa, wb) => 'H',
                    _ => 'G',
                }
            };
            let before = t.saturating_sub(BEFORE)..=t;
            let side = |i: usize| -> String { before.clone().map(|u| letter(&turns[u], i, t - u)).collect() };
            let tiles = |i: usize| -> Vec<P> { before.clone().map(|u| m.tile(seen(turns[u].fighters[i].pos))).collect() };
            let mut given = Vec::new();
            for (u, i) in before.clone().take(t - before.start()).flat_map(|u| [(u, 0), (u, 1)]) {
                let (s, left) = (&turns[u], t - u);
                if letter(s, i, left) != 'W' || letter(&turns[u + 1], i, left - 1) == 'W' {
                    continue;
                }
                let [wa, wb] = [i, 1 - i].map(|x| m.waits.iter().position(|w| *w == wait_of(s, x)).unwrap());
                let keep = race.moves(m, left, seen(s.fighters[i].pos), seen(s.fighters[1 - i].pos), wa, wb);
                // (the moves of the mirror image are those of the first pad's side)
                let go = |g: usize| if *at == pads[0].1 { g } else { upside_down(g) };
                let (_, safe) = d.turn(shots, s, i);
                let keep: Vec<bool> = keep.into_iter().map(|g| safe[go(g)]).collect();
                let off = |i: usize| !m.waits.contains(&wait_of(&turns[u + 1], i));
                given.push(json!({ "side": i ^ us, "left": left, "kept": keep.len(), "safe": keep.iter().filter(|x| **x).count(), "slowed": off(i),
                    "hp": [s.fighters[i].hp, s.fighters[1 - i].hp] }));
            }
            let by = took.iter().find(|x| x.0 == *pad && x.1 >= t).map(|x| x.2 ^ us);
            out.push(json!({ "pad": pad, "t": t, "by": by, "us": side(us), "them": side(1 - us), "our_way": tiles(us), "their_way": tiles(1 - us), "given": given }));
        }
    }
    Ok(json!({ "fills": out }))
}

struct Pads<'a> {
    m: &'a MoveMap,
    gun: usize,
    /// the pads of one kind: number, tile
    pads: Vec<(usize, P)>,
    /// to the first of them, the others being its mirror images top to bottom: feet, gun, both
    walks: [Walks; 3],
}

impl<'a> Pads<'a> {
    fn new(e: &Engine, m: &'a MoveMap, pads: Vec<(usize, P)>) -> Pads<'a> {
        let same = MoveMap::new(e, |_| true);
        let dodge = Dodge::new(e, &same);
        let labels = dodge.labels(&dodge.shots(), e.rules.attacks[dodge.gun].cooldown, 1);
        let push = e.rules.attacks.iter().find_map(|a| if let AttackKind::Burst { push } = a.kind { Some(push) } else { None }).unwrap();
        // the other next to us with a wall within reach of its push behind us
        let slam = m.layer(|a, b, _, wb| {
            let (d, mut p) = (octant(b, a).unwrap(), a);
            chebyshev(a, b) == 1 && wb.held == 0 && (0..push).any(|_| {
                let hit = e.map.step_blocked(p, d);
                p = add(p, DIR_VEC[d as usize]);
                hit
            })
        });
        let (no_shot, no_slam) = (labels.ends(1, 0).unwrap(), m.outside(&slam));
        let waits = e.rules.attacks[dodge.gun].cooldown as usize + 1;
        let to = |clear, always, waits| walks(m, pads[0].1, clear, always, waits, AHEAD);
        let walks = [to(None, None, 1), to(Some(no_shot), None, waits), to(Some(no_shot), Some(&no_slam), waits)];
        Pads { m, gun: dodge.gun, pads, walks }
    }
}

/// A recorded game, `us` the seat we follow.
fn game(d: &Pads, replay: &str, us: usize) -> Result<Value, String> {
    let r = parse_replay(replay)?;
    let e = &r.engine;
    if !e.map.floor_tiles().map(|p| d.m.tile_at(p)).eq(d.m.tiles.iter().copied()) {
        return Err("another map".into());
    }
    let mut s = e.new_match(r.seed);
    let (mut events, mut picks, mut still) = (Vec::new(), Vec::new(), [0; 2]);
    let (mut lost, mut powered, mut extra) = ([0; 2], [0; 2], [0; 2]);
    let mut hp = [Vec::new(), Vec::new()];
    // by side, kind of walk and pad: turns by turn
    let mut turns = vec![vec![vec![Vec::new(); d.pads.len()]; 3]; 2];
    for t in &r.ticks {
        if s.result.is_some() {
            break;
        }
        let tick = s.tick as usize;
        for i in 0..2 {
            hp[i].push(s.fighters[i].hp);
            let waits = [i, 1 - i].map(|x| d.m.waits.iter().position(|w| *w == wait_of(&s, x)));
            let (a, b) = (d.m.tile_at(s.fighters[i].pos), d.m.tile_at(s.fighters[1 - i].pos));
            for (n, (pad, at)) in d.pads.iter().enumerate() {
                let seen = |t: u16| {
                    let p = d.m.tile(t);
                    if *at == d.pads[0].1 { t } else { d.m.tile_at([p[0], e.map.h - 1 - p[1]]) }
                };
                let (a, b) = (seen(a), seen(b));
                for (kind, walks) in d.walks.iter().enumerate() {
                    let p = (s.fighters[1 - i].cd_attack[d.gun] as usize).min(walks[0].len() - 1);
                    let inside = |k: usize| chebyshev(*at, e.map.center) <= zone_radius_at(&e.rules, &e.map, s.tick + k as i32);
                    let k = match waits {
                        [Some(wa), Some(wb)] if s.pads[*pad].available => match (1..=AHEAD).find(|k| d.m.has(&walks[*k][p], a, b, wa, wb)) {
                            Some(k) if !inside(k) => -1,
                            k => k.map_or(0, |k| k as i32),
                        },
                        _ => -1,
                    };
                    turns[i][kind][n].push(k);
                }
            }
        }
        let before = s;
        e.step_events(&mut s, &t.turns, &mut events);
        let mut hurt = [0; 2];
        let on = |i: usize| before.fighters[i].power_until != NO_BUFF || s.fighters[i].power_until != NO_BUFF;
        for x in &events {
            let (hit, damage, by) = match x {
                Event::Hit { attacker, target, damage, .. } | Event::WallSlam { attacker, target, damage } => (vec![*target], *damage, Some(*attacker as usize - 1)),
                Event::Collision { attacker, fighters, damage } => (fighters.to_vec(), *damage, Some(*attacker as usize - 1)),
                Event::ZoneDamage { fighter, damage } => (vec![*fighter], *damage, None),
                _ => continue,
            };
            for f in hit.iter().map(|f| *f as usize - 1) {
                hurt[f] += damage;
                if by.is_some_and(|by| by != f && on(by)) {
                    powered[f] += damage;
                    extra[f] += damage / 3;
                }
            }
        }
        for i in 0..2 {
            lost[i] += hurt[i];
            let mut healed = s.fighters[i].hp - before.fighters[i].hp + hurt[i];
            for x in &events {
                if let Event::Pickup { fighter, pad, kind, pos } = x {
                    if *fighter as usize == i + 1 {
                        let got = if *kind == PadKind::Health { std::mem::take(&mut healed) } else { 0 };
                        let o = before.fighters[1 - i].pos;
                        picks.push(json!({ "t": tick, "side": i ^ us, "pad": pad - 1, "kind": kind.name(), "healed": got,
                            "apart": chebyshev(o, *pos), "saw": can_see(&e.rules, &e.map, o, *pos), "still": still[1 - i] }));
                    }
                }
            }
            if healed != 0 {
                return Err(format!("turn {tick}: {healed} hp of fighter {i} not explained"));
            }
        }
        for i in 0..2 {
            still[i] = if s.fighters[i].pos == before.fighters[i].pos { still[i] + 1 } else { 0 };
        }
    }
    let side = |i: usize| json!({ "hp": hp[i], "feet": turns[i][0], "gun": turns[i][1], "both": turns[i][2] });
    let seats = |x: [i32; 2]| [x[us], x[1 - us]];
    Ok(json!({ "us": side(us), "them": side(1 - us), "picks": picks, "lost": seats(lost), "powered": seats(powered), "extra": seats(extra) }))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped("columns-21");
    // (the way to one pad is not the same seen from another part of the map)
    let m = MoveMap::new(&e, |m| !m.x && !m.y);
    let kind = if args.iter().any(|a| a == "--power") { PadKind::Power } else { PadKind::Health };
    let pads: Vec<(usize, P)> = e.map.pads.iter().enumerate().filter(|(_, p)| p.kind == kind).map(|(n, p)| (n, p.pos)).collect();
    assert!(pads.iter().all(|(_, p)| *p == pads[0].1 || *p == [pads[0].1[0], e.map.h - 1 - pads[0].1[1]]));
    if args.iter().any(|a| a == "--fills") {
        let (race, same) = (Race::new(&m, pads[0].1, BEFORE, AHEAD), MoveMap::new(&e, |_| true));
        let dodge = Dodge::new(&e, &same);
        let shots = dodge.shots();
        all(&args[0], &args[1], |replay, us| fills(&dodge, &shots, &m, &pads, &race, replay, us));
    } else {
        let d = Pads::new(&e, &m, pads);
        all(&args[0], &args[1], |replay, us| game(&d, replay, us));
    }
}

/// One line for every game of the list.
fn all(list: &str, dir: &str, one: impl Fn(&str, usize) -> Result<Value, String> + Sync) {
    let list = std::fs::read_to_string(list).unwrap();
    let games: Vec<&str> = list.lines().collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |x| x.get()) {
            sc.spawn(|| loop {
                let Some(line) = games.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { return };
                let f: Vec<&str> = line.split('\t').collect();
                let us: usize = f[1].parse().unwrap();
                let mut out = match std::fs::read_to_string(format!("{dir}/{}.jsonl", f[0])).map_err(|e| e.to_string()).and_then(|t| one(&t, us)) {
                    Err(why) => json!({ "failed": why }),
                    Ok(out) => out,
                };
                (out["id"], out["other"]) = (json!(f[0]), json!(f[2]));
                println!("{out}");
            });
        }
    });
}
