//! hidplay LIST DIR OUT WEIGHTS.f32 [--turns N] [--every N] [--games N]: what shots from out of sight really cost a fighter that songbird
//! does not see, played out in the engine. Songbird's turns are the recorded ones (it does not see us, so what we do changes
//! nothing for it until it does); ours are picked in different ways from the same position. Only shots fired while it does not
//! see us count. Every way but the first dodges a shot it sees (all of its moves of two turns tried, on what it sees).

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::movemap::facts::Facts;
use victris_engine::movemap::GOS;
use victris_engine::observe::View;
use victris_engine::replay::parse_replay;
use victris_engine::rules::AttackKind;
use victris_engine::state::State;
use victris_engine::stayout::go_of;
use victris_engine::turn::{DirIn, RawTurn};
use victris_engine::unseen::{Tables, Unseen};
use victris_engine::Engine;

const ARMS: [&str; 13] = ["record", "record, dodging", "least risk", "stand", "record unless 0.02 hp safer", "record unless 0.05 hp safer", "record unless 0.2 hp safer", "record unless 0.1 hp safer", "record unless 0.05 hp safer, then any move", "record unless 0.05 hp safer, then the worst", "any move in one turn of ten", "counted in full", "record unless 0.5 hp better, counted in full"];
/// What every position is worth from there on (the file in the environment's STILL), for the ways that count in full.
static STILL: std::sync::OnceLock<victris_engine::stillworth::Worth> = std::sync::OnceLock::new();
const TAIL: usize = 5;

fn go(k: usize) -> RawTurn {
    match k {
        0 => RawTurn::default(),
        1..=8 => RawTurn { mv: DirIn::Dir(k as u8 - 1), ..Default::default() },
        _ => RawTurn { dash: DirIn::Dir(k as u8 - 9), ..Default::default() },
    }
}

/// The least hp each of our moves can lose to what is in sight in the air, over four ticks (any second move, then stand).
fn dodge(e: &Engine, s: &State, i: usize, v: &View) -> Option<[i32; GOS]> {
    let mine = i as u8;
    let seen = |id: u32| v.projectiles.iter().any(|p| p.id == id);
    let mut b = *s;
    let keep: Vec<_> = s.projectiles().iter().filter(|p| p.owner != mine && seen(p.id)).copied().collect();
    let areas: Vec<_> = s.areas[..s.n_areas as usize].iter().filter(|a| a.owner != mine && v.areas.iter().any(|x| x.id == a.id)).copied().collect();
    if keep.is_empty() && areas.is_empty() {
        return None;
    }
    keep.iter().enumerate().for_each(|(k, p)| b.projectiles[k] = *p);
    b.n_projectiles = keep.len() as u8;
    areas.iter().enumerate().for_each(|(k, a)| b.areas[k] = *a);
    b.n_areas = areas.len() as u8;
    b.fighters[i].hp = 130;
    let hp = |s: &State| 130 - s.fighters[i].hp;
    let play = |s: &State, g: usize| {
        let mut n = *s;
        if n.result.is_some() {
            return n;
        }
        let mut t = [RawTurn::default(); 2];
        t[i] = go(g);
        e.step(&mut n, &t);
        n
    };
    Some(std::array::from_fn(|g| {
        let one = play(&b, g);
        (0..GOS).map(|h| hp(&play(&play(&play(&one, h), 0), 0))).min().unwrap()
    }))
}

#[derive(Clone, Copy)]
struct Got {
    gun: i32,
    hits: i32,
    frost: i32,
    /// turns out of its sight, turns on which the move was not the recorded one
    hidden: i32,
    other: i32,
    shots: i32,
    says: f32,
    /// by turn of the window in which it was fired, the hp of the shots
    by: [i32; 48],
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let of = |n: &str, or: usize| args.windows(2).find(|a| a[0] == n).map_or(or, |a| a[1].parse().unwrap());
    let (turns, every, games) = (of("--turns", 5), of("--every", 5), of("--games", 10000));
    let e = Engine::shipped("columns-21");
    let facts = &Facts::of_feet(&e);
    let w: Vec<f32> = std::fs::read(&args[3]).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    let t = Tables::new(&e, facts, w);
    if let Ok(f) = std::env::var("STILL") {
        STILL.get_or_init(|| victris_engine::stillworth::Worth::unpacked(t.m, &std::fs::read(f).unwrap()).unwrap());
    }
    let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap() as u8;
    let ice = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Area { .. })).unwrap() as u8;
    let list: Vec<String> = std::fs::read_to_string(&args[0]).unwrap().lines().map(|l| l.split('\t').next().unwrap().to_string()).take(games).collect();
    let (next, out) = (AtomicUsize::new(0), Mutex::new(std::fs::File::create(&args[2]).unwrap()));
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| loop {
                let k = next.fetch_add(1, Relaxed);
                let Some(id) = list.get(k) else { return };
                let Ok(text) = std::fs::read_to_string(format!("{}/{id}.jsonl", args[1])) else { eprintln!("no {id}"); continue };
                let Some(r) = parse_replay(&text).ok().filter(|r| r.engine.rules.hash == e.rules.hash) else { eprintln!("not {id}"); continue };
                let Some(i) = (0..2).find(|i| r.bots[1 - i] == std::env::var("WHO").unwrap_or("songbirdx_com".into())) else { eprintln!("no songbird {id}"); continue };
                let mut s = r.engine.new_match(r.seed);
                let mut u = Unseen::new(&t);
                let mut since = 0;
                let mut lines = String::new();
                for (k, turn) in r.ticks.iter().enumerate() {
                    if s.result.is_some() {
                        break;
                    }
                    let v = View::from_state(&e, &s, i);
                    u.told(&v);
                    let hidden = v.enemy.is_none();
                    since = if hidden { since + 1 } else { 0 };
                    // (what stands behind the odds of a shot: is their gun ready, do they fire, from where)
                    if hidden && std::env::var_os("FIRED").is_some() {
                        let o = &s.fighters[1 - i];
                        let ready = o.cd_attack[gun as usize] == 0 && o.state == victris_engine::FState::Idle;
                        let mut x = s;
                        let mut ev = Vec::new();
                        e.step_events(&mut x, &turn.turns, &mut ev);
                        let shot = ev.iter().find_map(|x| match x { Event::ProjectileSpawn { owner, pos, target, .. } if *owner as usize == 2 - i => Some((*pos, [target[0] - pos[0], target[1] - pos[1]])), _ => None });
                        let all = u.best_from();
                        let b = t.m.place(t.m.tile_at(x.fighters[1 - i].pos));
                        // the tiles with half a percent and up: chance and best shot
                        let list: Vec<String> = all.iter().enumerate().filter(|x| x.1 .0 > 0.002 || x.0 == b).map(|(k, x)| format!("{}{:.4}:{:.4}", if k == b { "*" } else { "" }, x.0, x.1)).collect();
                        println!("F\t{}\t{}\t{}\t{:.3}\t{}\t{}\t{}\t{}", ready as u8, shot.is_some() as u8, since, shot.map_or(-1.0, |f| u.made_of(f.0, f.1).2), list.join(" "), go_of(&turn.turns[1 - i]), o.cd_move, o.cd_dash);
                    }
                    if hidden && (since - 1) % every == 0 {
                        let first = u.risk_hp();
                        // (turns until the recorded two see each other: from then on its turns are an answer to the recorded ones)
                        let mut x = s;
                        let mut open = 0;
                        while open < turns && r.ticks.len() > k + open && x.result.is_none() && View::from_state(&e, &x, i).enemy.is_none() {
                            e.step(&mut x, &r.ticks[k + open].turns);
                            open += 1;
                        }
                        let real = run(&e, &r, &s, &u, first, i, k, 0, turns, open, gun, ice);
                        for (n, name) in ARMS.iter().enumerate().filter(|x| std::env::var("ARMS").map_or(true, |a| a.split(',').any(|a| a.parse() == Ok(x.0)))) {
                            let g = run(&e, &r, &s, &u, first, i, k, n, turns, open, gun, ice);
                            lines += &format!("{id}\t{}\t{}\t{name}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.3}\t{}\n", s.tick, u.seen.map_or(999, |x| s.tick - x), g.gun, g.hits, g.frost, g.hidden, g.other, g.shots, g.says, real.by[..g.hidden as usize].iter().sum::<i32>());
                        }
                    }
                    e.step(&mut s, &turn.turns);
                }
                if std::env::var_os("RATE").is_some() {
                    println!("R\t{id}\t{:.3}", u.fires);
                }
                use std::io::Write;
                out.lock().unwrap().write_all(lines.as_bytes()).unwrap();
            });
        }
    });
}

fn seen_shot(v: &View, id: u32) -> bool {
    v.projectiles.iter().any(|p| p.id == id)
}

#[allow(clippy::too_many_arguments)]
fn run(e: &Engine, r: &victris_engine::replay::Replay, from: &State, u: &Unseen, first: Option<[Option<f32>; GOS]>, i: usize, k: usize, arm: usize, turns: usize, open: usize, gun: u8, ice: u8) -> Got {
    let (mut s, mut u, mut got, hp0) = (*from, u.clone(), Got { gun: 0, hits: 0, frost: 0, hidden: 0, other: 0, shots: 0, says: 0.0, by: [0; 48] }, from.fighters[i].hp);
    let mut why = Vec::new();
    let (mut counted, mut iced, mut events, mut over) = (Vec::new(), Vec::new(), Vec::new(), usize::MAX);
    for h in 0.. {
        let v = View::from_state(e, &s, i);
        if h > 0 {
            u.told(&v);
        }
        if over == usize::MAX && (h >= turns.min(open) || v.enemy.is_some()) {
            over = h;
        }
        if over != usize::MAX && h >= over + TAIL {
            break;
        }
        let Some(turn) = r.ticks.get(k + h) else { break };
        let hidden = over == usize::MAX;
        let real = go_of(&turn.turns[i]);
        let mut ours = turn.turns[i];
        if arm > 0 {
            let risk = Some(()).filter(|_| hidden).and_then(|_| if h == 0 { first } else if arm == 3 { None } else { u.risk_hp() });
            let may = |g: usize| risk.map_or(g == 0 || g == real, |r| r[g].is_some());
            let hp = |g: usize| risk.and_then(|r| r[g]).unwrap_or(0.0);
            let least = (0..GOS).filter(|g| may(*g)).min_by(|a, b| hp(*a).total_cmp(&hp(*b))).unwrap_or(0);
            let real = if may(real) { real } else { 0 };
            let unless = |by: f32| if hp(real) - hp(least) > by { least } else { real };
            let want = match arm {
                _ if !hidden => 0,
                1 => real,
                2 => least,
                3 => 0,
                4 => unless(0.02),
                5 => unless(0.05),
                6 => unless(0.2),
                // (controls: its shots are aimed at the recorded way, so any other way loses less to them)
                11 | 12 => {
                    let all = STILL.get().filter(|_| hidden).and_then(|w| u.counted(w)).unwrap_or([None; GOS]);
                    let hp = |g: usize| all[g].unwrap_or(-1000.0);
                    let best = (0..GOS).max_by(|a, b| hp(*a).total_cmp(&hp(*b))).unwrap();
                    if hp(best) - hp(real) > if arm == 11 { 0.0 } else { 0.5 } { best } else { real }
                }
                8 | 9 | 10 => {
                    let all: Vec<usize> = (0..GOS).filter(|g| may(*g) && *g != real).collect();
                    let dice = (s.tick as u64 * 0x9E37_79B9_7F4A_7C15 ^ r.seed as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9) >> 33;
                    let go_other = if arm == 10 { dice % 10 == 3 } else { hp(real) - hp(least) > 0.05 };
                    match all.len() {
                        n if n == 0 || !go_other => real,
                        _ if arm == 9 => *all.iter().max_by(|a, b| hp(**a).total_cmp(&hp(**b))).unwrap(),
                        n => all[(dice / 10) as usize % n],
                    }
                }
                _ => unless(0.1),
            };
            let play = dodge(e, &s, i, &v).filter(|d| d[want] > 0).map_or(want, |d| (0..GOS).min_by(|a, b| (d[*a], hp(*a)).partial_cmp(&(d[*b], hp(*b))).unwrap()).unwrap());
            if hidden {
                got.says += hp(play);
                got.other += (play != go_of(&turn.turns[i])) as i32;
            }
            ours = go(play);
        }
        let made = (u.clone(), s.tick - u.seen.unwrap_or(-999));
        got.hidden += hidden as i32;
        let mut both = turn.turns;
        both[i] = ours;
        s.fighters[i].hp = 130;
        let from_hit = s.fighters[i];
        e.step_events(&mut s, &both, &mut events);
        for x in &events {
            match x {
                Event::ProjectileSpawn { projectile, owner, pos, target, .. } if hidden && *owner as usize == 2 - i => {
                    if arm == 2 && std::env::var_os("WHY").is_some() {
                        why.push((*projectile, h, made.0.made_of(*pos, [target[0] - pos[0], target[1] - pos[1]]), chebyshev(*pos, s.fighters[i].pos), made.1));
                    }
                    counted.push((*projectile, h));
                    got.shots += 1;
                }
                Event::AreaSpawn { area, owner, .. } if hidden && *owner as usize == 2 - i => iced.push(*area),
                _ => {}
            }
        }
        let on_us = |a: u8| events.iter().filter_map(|x| match x { Event::Hit { target, attack, damage, .. } if *target as usize == i + 1 && *attack == a => Some(*damage), _ => None }).sum::<i32>();
        let ended = |id: u32| events.iter().any(|x| matches!(x, Event::ProjectileEnd { projectile, reason: "hit", .. } if *projectile == id));
        if let Some(c) = counted.iter().find(|c| ended(c.0)) {
            let d = on_us(gun);
            got.gun += d;
            got.by[c.1] += d;
            got.hits += (d > 0) as i32;
            if let Some(w) = why.iter().find(|w| w.0 == c.0 && d > 0) {
                let f = &from_hit;
                println!("hit {d} flew {} there {:.4} load {:.2} aim {:.2} far {} ago {} seen {} state {:?} step {} dash {}", h - w.1, w.2 .0, w.2 .1, w.2 .2, w.3, w.4, seen_shot(&v, c.0), f.state, f.cd_move, f.cd_dash);
            }
        }
        if events.iter().any(|x| matches!(x, Event::AreaExplode { area, .. } if iced.contains(area))) {
            got.frost += on_us(ice);
        }
        if s.result.is_some() {
            break;
        }
        s.fighters[i].hp = hp0;
    }
    got
}
