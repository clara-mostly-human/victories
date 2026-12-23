//! gaps MAP FILE...: how a fighter uses its gun and its dash, in self-play and in real games, counted the same way. FILE.own: lesson games (only the turns of a side in a stretch in which it plays
//! its best turn every time, games against an attacker left out unless RIVALS is set, which counts our side alone); LIST.list: real games, a line "replay.jsonl ..." each, songbird's seat and the other
//! apart. A line a game and seat group: group, then a pair "how often / of how many" for each thing counted (see NAMES). checks/gaps.py adds them up.
use std::collections::HashMap;
use victris_engine::events::Event;
use victris_engine::geom::DIR_VEC;
use victris_engine::observe::can_see;
use victris_engine::ownlog::Game;
use victris_engine::replay::parse_replay;
use victris_engine::turn::{AttackIn, DirIn, TargetIn};
use victris_engine::{Engine, FState, RawTurn, State};
pub const NAMES: [&str; 20] = ["hit in sight, with the power-up", "hit in sight, without", "fires, loaded, 1 to 8 ticks out of sight", "shot at 3 to 4 tiles steps closer", "fires at 3 to 4 tiles, loaded",
    "hit from 3 to 4 tiles", "hit from 3 to 4, its dash ready", "hit from 3 to 4, its dash loading", "dashes out of sight, dash ready", "hit out of sight, 1 to 8 ticks", "hit from 1 to 2 tiles", "hit from 5 and more, in sight",
    "fires at 3 to 4, its dash ready", "fires at 3 to 4, its dash loading", "hit in sight, all", "fires at 1 to 2 tiles, loaded", "fires at 5 to 7 in sight, loaded", "target of a shot at 3 to 4 steps or dashes that tick", "hit from 3 to 4 that is a step closer", "hit from 3 to 4 standing"];

fn stretch(id: u64, i: usize, tick: i32) -> bool {
    const LONG: u64 = 120;
    let mix = |x: u64| { let x = (x ^ x >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9); let x = (x ^ x >> 27).wrapping_mul(0x94d0_49bb_1331_11eb); x ^ x >> 31 };
    let of = mix(id.wrapping_add(0x9e37_79b9_7f4a_7c15));
    mix(of ^ ((tick as u64 + of % LONG) / LONG * 2 + i as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15)) & 1 == 1
}
/// Does the shot of fighter `x` in the first of these turns hurt?
fn hits(e: &Engine, s: &State, turns: &[[RawTurn; 2]], x: usize) -> bool {
    let (mut s, mut ev, mut mine) = (*s, Vec::new(), None);
    s.result = None;
    for k in 0..turns.len().min(16) {
        ev.clear();
        e.step_events(&mut s, &turns[k], &mut ev);
        for (n, v) in ev.iter().enumerate() {
            match v {
                Event::ProjectileSpawn { projectile, owner, .. } if k == 0 && *owner as usize - 1 == x => mine = Some(*projectile),
                Event::Hit { .. } => if let Some(Event::ProjectileEnd { projectile, .. }) = ev.get(n + 1) { if Some(*projectile) == mine { return true; } },
                _ => {}
            }
        }
        if mine.is_none() || !s.projectiles().iter().any(|p| Some(p.id) == mine) || s.result.is_some() { return false; }
    }
    false
}
/// `s`: the true positions, `turns`: what was played, `shot`: whether fighter x fired its gun at t and hurt; `counts`: whether its turn at t counts
fn count(e: &Engine, gun: usize, s: &[Option<State>], turns: &[[RawTurn; 2]], shot: &dyn Fn(usize, usize) -> Option<bool>, counts: &dyn Fn(usize, usize) -> bool, group: &dyn Fn(usize) -> &'static str, out: &mut String) {
    let far = |p: [i32; 2], q: [i32; 2]| (p[0] - q[0]).abs().max((p[1] - q[1]).abs());
    let mut c = [[[0u32; 2]; NAMES.len()]; 2];
    let mut seen = -99i32;
    for t in 0..s.len().saturating_sub(1) {
        let (Some(a), Some(b)) = (&s[t], &s[t + 1]) else { continue };
        let see = can_see(&e.rules, &e.map, a.fighters[0].pos, a.fighters[1].pos);
        if see { seen = t as i32; }
        for x in 0..2 {
            let (f, o) = (&a.fighters[x], &a.fighters[1 - x]);
            if f.state != FState::Idle || !counts(t, x) { continue; }
            let mut add = |k: usize, yes: bool| { c[x][k][0] += yes as u32; c[x][k][1] += 1; };
            let dash = turns[t][x].dash != RawTurn::IDLE.dash;
            if !see && f.cd_dash == 0 { add(8, dash); }
            if f.cd_attack[gun] != 0 { continue; }
            let d = far(f.pos, o.pos);
            let hit = shot(t, x);
            let fired = hit.is_some();
            let ago = t as i32 - seen;
            if !see {
                if (1..=8).contains(&ago) { add(2, fired); if let Some(h) = hit { add(9, h); } }
                continue;
            }
            match d { 0..=2 => add(15, fired), 3..=4 => { add(4, fired); add(if o.cd_dash == 0 { 12 } else { 13 }, fired); } 5..=7 => add(16, fired), _ => {} }
            let Some(h) = hit else { continue };
            add(if f.power_until > t as i32 { 0 } else { 1 }, h);
            add(14, h);
            match d {
                0..=2 => add(10, h),
                3..=4 => {
                    let nd = far(b.fighters[x].pos, o.pos);
                    add(3, nd < d); add(5, h); add(if o.cd_dash == 0 { 6 } else { 7 }, h);
                    if nd < d { add(18, h); } else if b.fighters[x].pos == f.pos { add(19, h); }
                    add(17, b.fighters[1 - x].pos != o.pos);
                }
                _ => add(11, h),
            }
        }
    }
    for x in 0..2 { *out += &format!("{} {}\n", group(x), c[x].iter().map(|v| format!("{} {}", v[0], v[1])).collect::<Vec<_>>().join(" ")); }
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = &Engine::shipped(&a[0]);
    let gun = e.rules.attacks.iter().position(|a| a.name == "ranged").unwrap();
    let rivals = std::env::var("RIVALS").is_ok();
    let mut files: Vec<String> = Vec::new();
    for f in &a[1..] {
        if f.ends_with(".list") { files.extend(std::fs::read_to_string(f).unwrap().lines().map(|l| l.split(' ').next().unwrap().to_string())); } else { files.push(f.clone()); }
    }
    println!("{}", NAMES.join(";"));
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| for _ in 0..std::env::var("THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(2) { sc.spawn(|| loop {
        let Some(f) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) else { break };
        let mut out = String::new();
        if !f.ends_with(".own") {
            let Ok(r) = parse_replay(&std::fs::read_to_string(f).unwrap()) else { continue };
            if r.engine.map.name != a[0] { continue }
            let (mut s, mut all, mut turns) = (r.engine.new_match(r.seed), Vec::new(), Vec::new());
            for t in &r.ticks { if s.result.is_some() { break } all.push(Some(s)); turns.push(t.turns); r.engine.step(&mut s, &t.turns); }
            all.push(Some(s));
            let sb = r.bots.iter().position(|n| n.contains("songbird") || n.contains("sonbird"));
            let shot = |t: usize, x: usize| -> Option<bool> {
                match turns[t][x].attack { AttackIn::Named { attack, .. } if attack as usize == gun => {}, _ => return None }
                let (b, c) = (all[t].as_ref()?, all[t + 1].as_ref()?);
                if c.fighters[x].cd_attack[gun] == 0 || b.fighters[x].cd_attack[gun] != 0 { return None }
                Some(hits(e, b, &turns[t..], x))
            };
            count(e, gun, &all, &turns, &shot, &|_, _| true, &|x| if Some(x) == sb { "songbird" } else { "against-it" }, &mut out);
            print!("{out}");
            continue;
        }
        let lines: HashMap<u64, String> = std::fs::read_to_string(f.replace(".own", ".txt")).unwrap_or_default().lines().filter_map(|l| Some((l.split(' ').next()?.parse().ok()?, l.to_string()))).collect();
        for g in Game::read_all(&std::fs::read(f).unwrap()) {
            let line = lines.get(&g.id).cloned().unwrap_or_default();
            // (" rival NAME SEAT": the attacker's seat)
            let rival = line.split(" rival ").nth(1).and_then(|r| r.split(' ').nth(1)?.parse::<usize>().ok());
            if rival.is_some() != rivals { continue }
            let by: HashMap<(i32, usize), usize> = g.recs.iter().enumerate().map(|(i, r)| ((r.tick, r.me as usize), i)).collect();
            let end = g.recs.iter().map(|r| r.tick).max().unwrap_or(0);
            let whole = |t: i32| -> Option<State> { let (i, j) = (*by.get(&(t, 0))?, *by.get(&(t, 1))?); let mut s = g.recs[i].s; s.fighters[1] = g.recs[j].s.fighters[1]; s.result = None; Some(s) };
            let all: Vec<Option<State>> = (0..=end).map(whole).collect();
            let went = |t: usize, v: usize| -> RawTurn {
                let (Some(Some(p)), Some(Some(q))) = (all.get(t), all.get(t + 1)) else { return RawTurn::IDLE };
                let (p, q) = (&p.fighters[v], &q.fighters[v]);
                let d = [(q.pos[0] - p.pos[0]).signum(), (q.pos[1] - p.pos[1]).signum()];
                let Some(d) = DIR_VEC.iter().position(|w| *w == d) else { return RawTurn::IDLE };
                if q.cd_dash > p.cd_dash { RawTurn { dash: DirIn::Dir(d as u8), ..RawTurn::IDLE } } else { RawTurn { mv: DirIn::Dir(d as u8), ..RawTurn::IDLE } }
            };
            let turns: Vec<[RawTurn; 2]> = (0..all.len()).map(|t| [went(t, 0), went(t, 1)]).collect();
            let shot = |t: usize, x: usize| -> Option<bool> {
                let (b, c) = (all[t].as_ref()?, all[t + 1].as_ref()?);
                if c.fighters[x].cd_attack[gun] == 0 || b.fighters[x].cd_attack[gun] != 0 { return None }
                let (r0, r1) = (&g.recs[by[&(t as i32, x)]].s, &g.recs[by[&(t as i32 + 1, x)]].s);
                let Some(p) = r1.projectiles().iter().find(|p| p.owner as usize == x && p.attack as usize == gun && !r0.projectiles().iter().any(|q| q.id == p.id)) else {
                    // (over in its first tick)
                    return Some(b.fighters[1 - x].hp - c.fighters[1 - x].hp >= 10);
                };
                let mut l = turns[t..].to_vec();
                l[0][x].attack = AttackIn::Named { attack: gun as u8, target: TargetIn::Tile(p.target) };
                Some(hits(e, b, &l, x))
            };
            count(e, gun, &all, &turns, &shot, &|t, x| t >= 12 && rival != Some(x) && stretch(g.id, x, t as i32), &|x| if rival == Some(x) { "attacker" } else { "own" }, &mut out);
        }
        print!("{out}");
    }); });
}
