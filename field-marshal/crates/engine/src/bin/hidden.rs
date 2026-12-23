//! The gun while the shooter can't see the other fighter, in recorded games.
//!
//! hidden LIST DIR > OUT          what both did: LIST has one game a line: id, the seat (0 or 1) of the fighter we
//!                                follow, the other's name
//! hidden LIST DIR --aim > OUT    what a plain table would have hit from the same tiles
//!
//! Both write one line a game, `us` the fighter we follow as the shooter and `them` the other one: every turn in which
//! the shooter could fire and did not see the other as the turn began. Tiles are mirrored so that the shooter ends the
//! turn in the top left quarter.
//! - `at`: where it ends the turn, `other`: where the other really stands then, `hid`: it does not see it then either,
//! - `last`: where it saw the other last, `ago`: how many ticks ago (none: never),
//! - `fired`: it did fire, `shot`: the shortest direction that gives the same flight, `way`: the tiles this crosses with
//!   nobody in its way, by tick, `hit`: the hp it took, `after`: ticks to the hit,
//! - `any`: of 360 directions all around, how many would have met the other on the way it really went.
//!
//! With --aim the table is the way the other took in half of the games, from every time it stood on the tile where the
//! shooter saw it last: where it was so many ticks later, if that is out of sight from here. The shot is the one that
//! most often meets it with no way out left from the tick on in which it sees the shot (`dir`, `says`: how often it meets
//! it at all and with no way out, from `seen` cases), and it is then tried on the other half of the games: `met` is the
//! ticks to the hit, `sure`: no way out. `shot`: the one that was really fired in that turn, what the table says of it,
//! and whether it met the other (false: that had a way out).
//! `real` has every shot the shooter fired in the game, `gun` its wait before each turn.
//!
//! The way the other went is the one it took in the game; a shot it had seen coming might have changed that.

use serde_json::{json, Value};
use std::collections::HashMap;
use victris_engine::events::Event;
use victris_engine::geom::P;
use victris_engine::movemap::dangers::{Dodge, Threat};
use victris_engine::movemap::{wait_of, Board, Mirror, MoveMap};
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::step::{fired, fly_on};
use victris_engine::{Engine, FState, Fighter, State};

/// The table looks this many ticks of flight ahead.
const FLIGHT: usize = 12;
/// and takes at most this many cases, spread over all there are.
const CASES: usize = 200;

struct Shot {
    dir: P,
    /// the hp it took and how many ticks later
    hit: Option<(i32, usize)>,
}

struct Game {
    /// as each turn begins, the end as well
    turns: Vec<State>,
    /// by turn: who dashed in it
    dashed: Vec<[bool; 2]>,
    /// by shooter: its shots by turn
    shots: [HashMap<usize, Shot>; 2],
}

fn read(d: &Dodge, replay: &str) -> Result<Game, String> {
    let r = parse_replay(replay)?;
    let e = &r.engine;
    if !e.map.floor_tiles().map(|p| d.m.tile_at(p)).eq(d.m.tiles.iter().copied()) {
        return Err("another map".into());
    }
    let mut s = e.new_match(r.seed);
    let mut g = Game { turns: vec![s], dashed: Vec::new(), shots: [HashMap::new(), HashMap::new()] };
    let (mut events, mut flying) = (Vec::new(), HashMap::new());
    for t in &r.ticks {
        if s.result.is_some() {
            break;
        }
        let tick = g.dashed.len();
        e.step_events(&mut s, &t.turns, &mut events);
        g.dashed.push([1, 2].map(|i| events.iter().any(|x| matches!(x, Event::Dash { fighter, .. } if *fighter == i))));
        let mut met = [None; 2];
        for x in &events {
            match x {
                Event::ProjectileSpawn { projectile, owner, pos, target, .. } => {
                    let i = *owner as usize - 1;
                    flying.insert(*projectile, (i, tick));
                    g.shots[i].insert(tick, Shot { dir: [target[0] - pos[0], target[1] - pos[1]], hit: None });
                }
                Event::ProjectileEnd { projectile, reason: "hit", .. } => {
                    let (i, from) = flying[projectile];
                    met[i] = Some(from);
                }
                _ => {}
            }
        }
        for x in &events {
            if let Event::Hit { attacker, attack, damage, .. } = x {
                let i = *attacker as usize - 1;
                if let (true, Some(from)) = (*attack as usize == d.gun, met[i]) {
                    g.shots[i].get_mut(&from).unwrap().hit = Some((*damage, tick - from));
                }
            }
        }
        g.turns.push(s);
    }
    Ok(g)
}

/// A turn in which the shooter could fire and did not see the other.
#[derive(Clone)]
struct Blind {
    t: usize,
    /// where the turn begins and where it ends for the shooter
    from: P,
    at: P,
    other: P,
    hid: bool,
    /// where it saw the other last, and in which turn
    last: Option<(P, usize)>,
}

fn blind(d: &Dodge, g: &Game, i: usize) -> Vec<Blind> {
    let sees = |s: &State| can_see(&d.e.rules, &d.e.map, s.fighters[i].pos, s.fighters[1 - i].pos);
    let (mut out, mut last) = (Vec::new(), None);
    for t in 0..g.dashed.len() {
        let (now, then) = (&g.turns[t], &g.turns[t + 1]);
        let f = &now.fighters[i];
        if sees(now) {
            last = Some((now.fighters[1 - i].pos, t));
        } else if f.cd_attack[d.gun] == 0 && f.state == FState::Idle {
            out.push(Blind { t, from: f.pos, at: then.fighters[i].pos, other: then.fighters[1 - i].pos, hid: !sees(then), last });
        }
    }
    out
}

fn turned(p: P, m: Mirror) -> P {
    [if m.x { -p[0] } else { p[0] }, if m.y { -p[1] } else { p[1] }]
}

fn mirrored(e: &Engine, p: P, m: Mirror) -> P {
    [if m.x { e.map.w - 1 - p[0] } else { p[0] }, if m.y { e.map.h - 1 - p[1] } else { p[1] }]
}

/// The shot fired by `i` in turn `t` from `at`: in how many ticks it meets the other on the way that one really went,
/// and whether it could not have got out of its way from the tick on in which it saw it.
fn meets(d: &Dodge, g: &Game, t: usize, i: usize, at: P, dir: P) -> Option<(usize, bool)> {
    let (rules, map) = (&d.e.rules, &d.e.map);
    let mut p = fired(rules, d.gun, at, dir)?;
    let (mut tiles, mut seen, mut could) = (Vec::new(), false, false);
    for k in 0..g.dashed.len() - t {
        let flies = fly_on(map, &mut p, &mut tiles);
        let s = &g.turns[t + k + 1];
        let o = &s.fighters[1 - i];
        if !g.dashed[t + k][1 - i] && tiles.contains(&o.pos) {
            return Some((k, !could));
        }
        if !flies {
            return None;
        }
        if !seen && can_see(rules, map, o.pos, p.pos) {
            seen = true;
            could = d.gets_out(o, s.tick, &d.shot(&p));
        }
    }
    None
}

fn turns(d: &Dodge, g: &Game, i: usize) -> Vec<Value> {
    let e = d.e;
    let around: Vec<P> = (0..360).map(|a| (a as f64).to_radians().sin_cos()).map(|(y, x)| [x, y].map(|c| (c * 1000.0).round() as i32)).collect();
    let line = |b: Blind| {
        let (_, _, m) = d.m.home(d.m.tile_at(b.at), d.m.tile_at(b.other));
        let shot = g.shots[i].get(&b.t);
        // (a push can have moved the shooter after its step: then it is fired from where it was pushed to)
        let aimed = shot.map(|s| d.aimed(b.at, s.dir));
        let known = |t: &Threat| d.all_shots(b.at).iter().find(|(_, k)| k.hits == t.hits).map(|(dir, _)| turned(*dir, m));
        let way = |t: &Threat| -> Vec<Vec<P>> {
            (0..t.hits.len()).map(|k| d.m.tiles.iter().map(|p| d.m.tile(*p)).filter(|p| d.hits(t, k, *p)).map(|p| mirrored(e, p, m)).collect()).collect()
        };
        json!({
            "t": b.t, "at": mirrored(e, b.at, m), "other": mirrored(e, b.other, m), "hid": b.hid,
            "last": b.last.map(|l| mirrored(e, l.0, m)), "ago": b.last.map(|l| b.t - l.1),
            "fired": shot.is_some(), "shot": aimed.as_ref().map(known), "way": aimed.as_ref().map(way),
            "hit": shot.and_then(|s| s.hit).map(|h| h.0), "after": shot.and_then(|s| s.hit).map(|h| h.1),
            "sure": shot.and_then(|s| meets(d, g, b.t, i, b.at, s.dir)).map(|h| h.1),
            "any": around.iter().filter(|dir| meets(d, g, b.t, i, b.at, **dir).is_some()).count(),
        })
    };
    blind(d, g, i).into_iter().map(line).collect()
}

/// A shot from one tile, tick by tick.
struct Flight {
    dir: P,
    /// by tick: the tiles it sweeps, and those from which it is then in sight
    sweeps: Vec<Board>,
    seen: Vec<Board>,
    /// by tick: what is still to come after it, and by the wait the tiles from which one gets out of its way
    rest: Vec<(Threat, Vec<Board>)>,
}

fn flights(d: &Dodge, at: P) -> Vec<Flight> {
    let (rules, map) = (&d.e.rules, &d.e.map);
    let flight = |dir: P| {
        let (mut p, mut tiles) = (fired(rules, d.gun, at, dir).unwrap(), Vec::new());
        let mut f = Flight { dir, sweeps: Vec::new(), seen: Vec::new(), rest: Vec::new() };
        for _ in 0..FLIGHT {
            let flies = fly_on(map, &mut p, &mut tiles);
            f.sweeps.push(d.board(tiles.iter().copied()));
            if !flies {
                break;
            }
            f.seen.push(d.board(d.m.tiles.iter().map(|t| d.m.tile(*t)).filter(|t| can_see(rules, map, *t, p.pos))));
            let rest = d.shot(&p);
            let outs = d.outs(&rest);
            f.rest.push((rest, outs));
        }
        f
    };
    d.all_shots(at).iter().map(|(dir, _)| flight(*dir)).collect()
}

/// Where a fighter ends a turn.
#[derive(Clone, Copy)]
struct Step {
    tile: u16,
    /// its wait on the movement map, unless it is slowed or stunned
    wait: Option<u8>,
    dashed: bool,
}

/// One fighter's way through one game.
struct Way<'a> {
    game: &'a Game,
    seat: usize,
    steps: Vec<Step>,
}

/// The ways of the same fighter in some games, and every time it stood on a tile: way, turn, mirror.
struct Table<'a> {
    ways: Vec<Way<'a>>,
    stood: Vec<Vec<(usize, usize, Mirror)>>,
}

fn table<'a>(d: &Dodge, games: impl Iterator<Item = (&'a Game, usize)>) -> Table<'a> {
    let step = |g: &Game, i: usize, t: usize| Step {
        tile: d.m.tile_at(g.turns[t].fighters[i].pos),
        wait: d.m.waits.iter().position(|w| *w == wait_of(&g.turns[t], i)).map(|w| w as u8),
        dashed: t > 0 && g.dashed[t - 1][i],
    };
    let ways: Vec<Way> = games.map(|(game, seat)| Way { game, seat, steps: (0..game.turns.len()).map(|t| step(game, seat, t)).collect() }).collect();
    let mut stood = vec![Vec::new(); (d.e.map.w * d.e.map.h) as usize];
    for (n, way) in ways.iter().enumerate() {
        for (t, s) in way.steps.iter().enumerate() {
            for m in &d.m.mirrors {
                stood[d.m.tile_at(mirrored(d.e, d.m.tile(s.tile), *m)) as usize].push((n, t, *m));
            }
        }
    }
    Table { ways, stood }
}

/// What the table says of each shot in turn `b`: how often it meets the other and how often that then has no way out,
/// and of how many cases. `flights` are those from the mirror image `m` of the tile it is fired from.
fn odds(d: &Dodge, table: &Table, flights: &[Flight], m: Mirror, b: &Blind) -> Option<(Vec<[u32; 2]>, usize)> {
    let e = d.e;
    let (last, then) = b.last?;
    let from = mirrored(e, b.from, m);
    let hidden = |(n, t, turn): &(usize, usize, Mirror)| {
        let (way, now) = (&table.ways[*n], t + b.t - then);
        let image = |s: &Step| mirrored(e, d.m.tile(s.tile), *turn);
        (now + 1 < way.steps.len() && !can_see(&e.rules, &e.map, from, image(&way.steps[now]))).then_some((way, now, *turn))
    };
    let cases: Vec<(&Way, usize, Mirror)> = table.stood[d.m.tile_at(mirrored(e, last, m)) as usize].iter().filter_map(hidden).collect();
    let cases: Vec<_> = cases.iter().step_by(cases.len().div_ceil(CASES).max(1)).collect();
    let mut hits = vec![[0; 2]; flights.len()];
    for (way, now, turn) in &cases {
        let steps: Vec<Step> = way.steps[now + 1..].iter().take(FLIGHT).map(|s| Step { tile: d.m.tile_at(mirrored(e, d.m.tile(s.tile), *turn)), ..*s }).collect();
        // (it did not get out of its way: does it have a way out from where it first sees it?)
        let gets_out = |f: &Flight, k: usize| match steps[k].wait {
            Some(w) => has(&f.rest[k].1[w as usize], steps[k].tile),
            None => {
                let s = &way.game.turns[now + 1 + k];
                d.gets_out(&Fighter { pos: d.m.tile(steps[k].tile), ..s.fighters[way.seat] }, s.tick, &f.rest[k].0)
            }
        };
        for (f, hits) in flights.iter().zip(&mut hits) {
            let mut first = None;
            for (k, s) in steps.iter().enumerate().take(f.sweeps.len()) {
                if !s.dashed && has(&f.sweeps[k], s.tile) {
                    hits[0] += 1;
                    hits[1] += !first.is_some_and(|k| gets_out(f, k)) as u32;
                    break;
                }
                if first.is_none() && f.seen.get(k).is_some_and(|b| has(b, s.tile)) {
                    first = Some(k);
                }
            }
        }
    }
    (!cases.is_empty()).then_some((hits, cases.len()))
}

/// The blind turns of all games, by shooter (us first): what the table of the other half of the games says.
fn aimed(d: &Dodge, games: &[(&Game, usize)]) -> Vec<[Vec<Value>; 2]> {
    let e = d.e;
    // by half of the games and by who is shot at (us first)
    let tables: Vec<Table> = (0..4).map(|h| table(d, games.iter().enumerate().filter(|(n, _)| n % 2 == h / 2).map(|(_, (g, us))| (*g, us ^ (h % 2))))).collect();
    let mut by = vec![Vec::new(); d.m.tiles.len()];
    for (n, (g, us)) in games.iter().enumerate() {
        for side in 0..2 {
            for b in blind(d, g, us ^ side) {
                let (at, _, m) = d.m.home(d.m.tile_at(b.at), d.m.tile_at(b.last.map_or(b.at, |l| l.0)));
                by[d.m.tiles.binary_search(&at).unwrap()].push((n, side, b, m));
            }
        }
    }
    let lines = parallel(by.len(), |i| {
        let flights = if by[i].is_empty() { Vec::new() } else { flights(d, d.m.tile(d.m.tiles[i])) };
        let line = |(n, side, b, m): &(usize, usize, Blind, Mirror)| {
            let (hits, seen) = odds(d, &tables[2 * (1 - n % 2) + (1 - side)], &flights, *m, b)?;
            let ((g, us), (last, then)) = (games[*n], b.last?);
            let share = |k: usize| hits[k].map(|h| (h as f64 / seen as f64 * 1e3).round() / 1e3);
            let best = (0..hits.len()).max_by_key(|k| (hits[*k][1], hits[*k][0]))?;
            let dir = turned(flights[best].dir, *m);
            let met = meets(d, g, b.t, us ^ side, b.at, dir);
            let shot = g.shots[us ^ side].get(&b.t).map(|s| {
                let way = d.aimed(mirrored(e, b.at, *m), turned(s.dir, *m)).hits;
                let k = d.all_shots(mirrored(e, b.at, *m)).iter().position(|x| x.1.hits == way);
                json!({ "says": k.map(share), "met": meets(d, g, b.t, us ^ side, b.at, s.dir).map(|x| x.1) })
            });
            let line = json!({
                "t": b.t, "at": mirrored(e, b.at, *m), "last": mirrored(e, last, *m), "ago": b.t - then, "hid": b.hid,
                "dir": flights[best].dir, "says": share(best), "seen": seen, "shot": shot, "met": met.map(|x| x.0), "sure": met.map(|x| x.1),
                "power": g.turns[b.t].fighters[us ^ side].power_until >= g.turns[b.t].tick,
            });
            Some((*n, *side, line))
        };
        by[i].iter().filter_map(line).collect::<Vec<_>>()
    });
    let mut out: Vec<[Vec<Value>; 2]> = games.iter().map(|_| [Vec::new(), Vec::new()]).collect();
    lines.into_iter().flatten().for_each(|(n, side, line)| out[n][side].push(line));
    out.iter_mut().flatten().for_each(|l| l.sort_by_key(|x| x["t"].as_u64()));
    out
}

fn has(b: &Board, tile: u16) -> bool {
    b[tile as usize >> 6] >> (tile & 63) & 1 == 1
}

/// `f` of 0 to n - 1, on all cores.
fn parallel<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let (next, out) = (std::sync::atomic::AtomicUsize::new(0), std::sync::Mutex::new(Vec::with_capacity(n)));
    std::thread::scope(|sc| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |x| x.get()) {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= n {
                    return;
                }
                let x = f(i);
                out.lock().unwrap().push((i, x));
            });
        }
    });
    let mut out = out.into_inner().unwrap();
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|x| x.1).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped("columns-21");
    let m = MoveMap::new(&e, |_| true);
    let d = Dodge::new(&e, &m);
    let (list, dir) = (std::fs::read_to_string(&args[0]).unwrap(), &args[1]);
    let list: Vec<Vec<&str>> = list.lines().map(|l| l.split('\t').collect()).collect();
    let games = parallel(list.len(), |n| std::fs::read_to_string(format!("{dir}/{}.jsonl", list[n][0])).map_err(|e| e.to_string()).and_then(|t| read(&d, &t)));
    let failed = |n: usize, why: &str| println!("{}", json!({ "id": list[n][0], "other": list[n][2], "failed": why }));
    let mut good = Vec::new();
    for (n, g) in games.iter().enumerate() {
        match g {
            Ok(g) => good.push((n, g, list[n][1].parse::<usize>().unwrap())),
            Err(why) => failed(n, why),
        }
    }
    let line = |n: usize, us: Value, them: Value| println!("{}", json!({ "id": list[n][0], "other": list[n][2], "us": us, "them": them }));
    if args.iter().any(|a| a == "--aim") {
        let all = aimed(&d, &good.iter().map(|(_, g, us)| (*g, *us)).collect::<Vec<_>>());
        for ((n, g, us), [ours, theirs]) in good.iter().zip(all) {
            let side = |i: usize, blind: Vec<Value>| {
                let mut real: Vec<(usize, i32)> = g.shots[i].iter().map(|(t, s)| (*t, s.hit.map_or(0, |h| h.0))).collect();
                real.sort();
                json!({ "blind": blind, "real": real, "gun": g.turns.iter().map(|s| s.fighters[i].cd_attack[d.gun]).collect::<Vec<_>>() })
            };
            line(*n, side(*us, ours), side(1 - us, theirs));
        }
    } else {
        let all = parallel(good.len(), |i| [0, 1].map(|side| json!(turns(&d, good[i].1, good[i].2 ^ side))));
        for ((n, ..), [ours, theirs]) in good.iter().zip(all) {
            line(*n, ours, theirs);
        }
    }
}
