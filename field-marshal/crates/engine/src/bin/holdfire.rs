//! holdfire MAP own FILES.own... | holdfire MAP real LIST: does a bot hold its fire where nothing can hit? For every turn in sight at 6 tiles or nearer on
//! which a side may fire its gun (and does not dash): over all lines it can fire along, the most moves of the other on that turn (stand, step, dash) after
//! which no later step or dash gets it out of the shot any more (the measure of solver-check/pillars-hits/pilsure.rs). Tab-separated, a line a turn: who
//! (the file's number and seat, or the bot's name and version), tiles apart, steps and dashes the other has, what it did (0 stood, 1 step, 2 dash), fired, ticks since
//! either of the two last moved, and the different answers of the lines: stand, steps and dashes caught;
//! then (own games) for that side: its search's value now, the same 20 ticks later (the result if the game is over by then), the result.
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::events::Event;
use victris_engine::geom::{chebyshev, DIR_VEC};
use victris_engine::observe::can_see;
use victris_engine::ownlog::Game;
use victris_engine::replay::parse_replay;
use victris_engine::turn::{AttackIn, DirIn, RawTurn, TargetIn};
use victris_engine::{Engine, FState, State};

fn go(k: usize) -> RawTurn {
    match k {
        0 => RawTurn::IDLE,
        1..=8 => RawTurn { mv: DirIn::Dir(k as u8 - 1), ..RawTurn::IDLE },
        _ => RawTurn { dash: DirIn::Dir(k as u8 - 9), ..RawTurn::IDLE },
    }
}

fn legal(e: &Engine, s: &State, v: usize) -> Vec<usize> {
    let f = &s.fighters[v];
    if f.state != FState::Idle { return vec![0]; }
    (0..17).filter(|g| match g { 0 => true, 1..=8 => f.cd_move == 0 && !e.map.step_blocked(f.pos, *g as u8 - 1), _ => f.cd_dash == 0 }).collect()
}

/// Can the one shot at still keep out of shot `id`?
fn out(e: &Engine, s: &State, v: usize, id: u32, deep: usize) -> bool {
    if s.result.is_some() || deep == 0 { return true; }
    legal(e, s, v).into_iter().any(|g| {
        let (mut t, mut u, mut ev) = (*s, [RawTurn::IDLE; 2], Vec::new());
        u[v] = go(g);
        e.step_events(&mut t, &u, &mut ev);
        for x in &ev { if let Event::ProjectileEnd { projectile, reason, .. } = x { if *projectile == id { return *reason != "hit"; } } }
        out(e, &t, v, id, deep - 1)
    })
}

/// For each line of fighter `i`, its own step being `mine`: is the other caught standing, by how many of its steps, of its dashes. The different ones.
fn caught(e: &Engine, s: &State, i: usize, mine: RawTurn, gun: usize) -> Vec<[u32; 3]> {
    let (v, me) = (1 - i, s.fighters[i].pos);
    let moves = legal(e, s, v);
    let gcd = |mut a: i32, mut b: i32| { while b != 0 { (a, b) = (b, a % b) } a.abs() };
    let mut all: Vec<[u32; 3]> = Vec::new();
    for dx in -8i32..=8 { for dy in -8i32..=8 {
        if (dx, dy) == (0, 0) || gcd(dx, dy) != 1 { continue; }
        let mut n = [0u32; 3];
        for &g in &moves {
            let (mut t, mut u, mut ev) = (*s, [RawTurn::IDLE; 2], Vec::new());
            u[i] = RawTurn { attack: AttackIn::Named { attack: gun as u8, target: TargetIn::Tile([me[0] + dx, me[1] + dy]) }, ..mine };
            u[v] = go(g);
            e.step_events(&mut t, &u, &mut ev);
            let Some(shot) = ev.iter().find_map(|x| match x { Event::ProjectileSpawn { projectile, owner, .. } if *owner as usize == i + 1 => Some(*projectile), _ => None }) else { break };
            let end = ev.iter().find_map(|x| match x { Event::ProjectileEnd { projectile, reason, .. } if *projectile == shot => Some(*reason == "hit"), _ => None });
            if match end { Some(h) => h, None => !out(e, &t, v, shot, 5) } { n[(g > 0) as usize + (g > 8) as usize] += 1; }
        }
        if n != [0; 3] && !all.contains(&n) { all.push(n); }
    } }
    all
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let gun = e.rules.attacks.iter().position(|w| w.name == "ranged").unwrap();
    let mut q: Vec<(String, usize, State, RawTurn, bool, u8, i32, [f32; 3])> = Vec::new();
    let went = |a: &victris_engine::state::Fighter, b: &victris_engine::state::Fighter| if b.cd_dash > a.cd_dash { 2 } else { (a.pos != b.pos) as u8 };
    let mut look = |who: String, i: usize, s: &State, to: [i32; 2], dash: bool, fired: bool, went: u8, quiet: i32, worth: [f32; 3]| {
        let p = [0, 1].map(|k| s.fighters[k].pos);
        if chebyshev(p[0], p[1]) > 6 || !can_see(&e.rules, &e.map, p[0], p[1]) || s.fighters[i].state != FState::Idle || s.fighters[i].cd_attack[gun] != 0 || dash { return; }
        let mine = (0..8u8).find(|d| { let v = DIR_VEC[*d as usize]; [p[i][0] + v[0], p[i][1] + v[1]] == to }).map_or(RawTurn::IDLE, |d| go(d as usize + 1));
        q.push((who, i, *s, mine, fired, went, quiet, worth));
    };
    if a[1] == "own" {
        for (n, f) in a[2..].iter().enumerate() {
            for g in Game::read_all(&std::fs::read(f).unwrap()) {
                let by: HashMap<(i32, usize), &State> = g.recs.iter().map(|r| ((r.tick, r.me as usize), &r.s)).collect();
                let val: HashMap<(i32, usize), f32> = g.recs.iter().filter_map(|r| Some(((r.tick, r.me as usize), r.q?))).collect();
                let end = g.recs.iter().map(|r| r.tick).max().unwrap_or(0);
                let mut moved = vec![0; end as usize + 2];
                for t in 1..=end {
                    let went = (0..2).any(|k| matches!((by.get(&(t - 1, k)), by.get(&(t, k))), (Some(a), Some(b)) if a.fighters[k].pos != b.fighters[k].pos));
                    moved[t as usize] = if went { t } else { moved[t as usize - 1] };
                }
                for r in &g.recs {
                    let i = r.me as usize;
                    let sign = if i == 0 { 1.0 } else { -1.0 };
                    let Some(n1) = by.get(&(r.tick + 1, i)) else { continue };
                    let (f0, f1) = (&r.s.fighters[i], &n1.fighters[i]);
                    look(format!("{n}.{i}"), i, &r.s, f1.pos, f1.cd_dash > f0.cd_dash, f1.cd_attack[gun] > f0.cd_attack[gun], went(&r.s.fighters[1 - i], &n1.fighters[1 - i]), r.tick - moved[r.tick as usize], [r.q.unwrap_or(f32::NAN) * sign, val.get(&(r.tick + 20, i)).copied().unwrap_or(g.z as f32) * sign, g.z as f32 * sign]);
                }
            }
        }
    } else {
        for f in std::fs::read_to_string(&a[2]).unwrap().lines() {
            let text = std::fs::read_to_string(f).unwrap();
            let head: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
            if head["map"] != a[0].as_str() { continue; }
            let Ok(r) = parse_replay(&text) else { continue };
            let mut s = r.engine.new_match(r.seed);
            let mut moved = 0;
            for t in &r.ticks {
                if s.result.is_some() { break; }
                let b4 = s;
                e.step(&mut s, &t.turns);
                let went_now = (0..2).any(|k| b4.fighters[k].pos != s.fighters[k].pos);
                for i in 0..2 {
                    let (f0, f1) = (&b4.fighters[i], &s.fighters[i]);
                    look(format!("{}:{}", head["bots"][i]["name"].as_str().unwrap_or("?").replace(' ', "_"), head["bots"][i]["version"].as_str().unwrap_or("?")), i, &b4, f1.pos, f1.cd_dash > f0.cd_dash, f1.cd_attack[gun] > f0.cd_attack[gun], went(&b4.fighters[1 - i], &s.fighters[1 - i]), b4.tick - moved, [0.0; 3]);
                }
                if went_now { moved = s.tick; }
            }
        }
    }
    let (next, lock) = (AtomicUsize::new(0), Mutex::new(()));
    std::thread::scope(|sc| for _ in 0..std::env::var("THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(3) { sc.spawn(|| while let Some((who, i, s, mine, fired, went, quiet, worth)) = q.get(next.fetch_add(1, Relaxed)) {
        let all = caught(&e, s, *i, *mine, gun).iter().map(|n| format!("{},{},{}", n[0], n[1], n[2])).collect::<Vec<_>>().join(";");
        let moves = legal(&e, s, 1 - i);
        let _one = lock.lock().unwrap();
        println!("{who}\t{}\t{}\t{}\t{went}\t{}\t{quiet}\t{all}\t{:.3}\t{:.3}\t{}", chebyshev(s.fighters[0].pos, s.fighters[1].pos), moves.iter().filter(|g| (1..9).contains(*g)).count(), moves.iter().filter(|g| **g > 8).count(), *fired as u8, worth[0], worth[1], worth[2]);
    }); });
}
