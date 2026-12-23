//! quickshot LIST: hidden turns of real games with the gun ready: could a straight shot have been within a tile of where the other stood in two ticks?
//! A line for each side and turn on which the other is out of sight, before the shooter's step and after it, and the gun is ready and it can act:
//! map, game, bot, version, tick, tiles apart (after the step), ticks since the other was last seen, what it fired (0 nothing, 1 a slower shot or a wall shot,
//! 2 a quick one), did that hurt, off a wall, a quick line from the tile it stepped to (0/1), from the tile it stood on, from any tile it could step to that
//! is still out of sight, the same with the ones in sight; and of the quick lines from the tile it stepped to: how many, and how many would have hurt with the
//! turns the other really made.
use victris_engine::events::Event;
use victris_engine::geom::DIR_VEC;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::turn::{AttackIn, DirIn, TargetIn};
use victris_engine::{Engine, FState, RawTurn, State};

/// The shot of fighter `x`: does it hurt within the turns given (then stands), off a wall; is it within a tile of `q` after at most 2 ticks, not off a wall.
fn fly(e: &Engine, s: &State, turns: &[[RawTurn; 2]], x: usize, q: [i32; 2], deep: usize) -> (bool, bool, bool) {
    let (mut s, mut ev, mut mine, mut wall, mut quick) = (*s, Vec::new(), None, false, false);
    for k in 0..deep {
        if s.result.is_some() { break; }
        ev.clear();
        e.step_events(&mut s, &turns.get(k).copied().unwrap_or([RawTurn::IDLE; 2]), &mut ev);
        for (n, v) in ev.iter().enumerate() {
            match v {
                Event::ProjectileSpawn { projectile, owner, .. } if k == 0 && *owner as usize - 1 == x => mine = Some(*projectile),
                Event::ProjectileBounce { projectile, .. } if Some(*projectile) == mine => wall = true,
                Event::Hit { .. } => if let Some(Event::ProjectileEnd { projectile, .. }) = ev.get(n + 1) { if Some(*projectile) == mine { return (true, wall, quick || (k < 2 && !wall)); } },
                _ => {}
            }
        }
        if mine.is_none() { return (false, false, false); }
        let Some(p) = s.projectiles().iter().find(|p| Some(p.id) == mine) else { break };
        if k < 2 && !wall && (p.pos[0] - q[0]).abs().max((p.pos[1] - q[1]).abs()) <= 1 { quick = true; }
    }
    (false, wall, quick)
}

fn main() {
    let gcd = |mut a: i32, mut b: i32| { while b != 0 { (a, b) = (b, a % b) } a.abs() };
    let lines: Vec<[i32; 2]> = (-8..=8).flat_map(|x| (-8..=8).map(move |y| [x, y])).filter(|d| *d != [0, 0] && gcd(d[0], d[1]) == 1).collect();
    let files: Vec<String> = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap().lines().map(String::from).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| for _ in 0..std::env::var("THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(2) { sc.spawn(|| while let Some(f) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        let Some(head) = text.lines().next().and_then(|h| serde_json::from_str::<serde_json::Value>(h).ok()) else { continue };
        if head["map"] == "arena-21" { continue; }
        let Ok(r) = parse_replay(&text) else { continue };
        let e = &r.engine;
        let game = std::path::Path::new(f).file_stem().unwrap().to_string_lossy().split('_').next().unwrap().to_string();
        let gun = e.rules.attacks.iter().position(|a| a.name == "ranged").unwrap();
        let turns: Vec<[RawTurn; 2]> = r.ticks.iter().map(|t| t.turns).collect();
        let (mut s, mut seen, mut out) = (e.new_match(r.seed), -1, String::new());
        for i in 0..turns.len() {
            if s.result.is_some() { break; }
            let sees = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
            if sees { seen = s.tick; }
            for x in 0..2 {
                let me = s.fighters[x];
                if sees || me.state != FState::Idle || me.cd_attack[gun] != 0 { continue; }
                let (t, q) = (turns[i][x], s.fighters[1 - x].pos);
                let own = RawTurn { attack: AttackIn::None, ..t };
                // where a turn without a shot puts it (the other standing)
                let to = |own: RawTurn| { let (mut n, mut pair) = (s, [RawTurn::IDLE; 2]); pair[x] = own; e.step(&mut n, &pair); n.fighters[x].pos };
                let p = to(own);
                let hid = |p: [i32; 2]| !can_see(&e.rules, &e.map, p, q);
                if !hid(p) { continue; }
                // the quick lines after `own`: how many, how many hurt with the turns really made
                let quick = |own: RawTurn, p: [i32; 2], all: bool| {
                    let (mut n, mut hit) = (0, 0);
                    for d in &lines {
                        let mut pair = [RawTurn::IDLE; 2];
                        pair[x] = RawTurn { attack: AttackIn::Named { attack: gun as u8, target: TargetIn::Tile([p[0] + d[0], p[1] + d[1]]) }, ..own };
                        if !fly(e, &s, &[pair], x, q, 2).2 { continue; }
                        n += 1;
                        if !all { return (1, 0); }
                        let mut real = turns[i..(i + 16).min(turns.len())].to_vec();
                        real[0][x] = pair[x];
                        hit += fly(e, &s, &real, x, q, 16).0 as i32;
                    }
                    (n, hit)
                };
                let fired = matches!(t.attack, AttackIn::Named { attack, .. } if attack as usize == gun);
                let (mut kind, mut hurt, mut wall) = (0, false, false);
                if fired {
                    let mut pair = [RawTurn::IDLE; 2];
                    pair[x] = t;
                    kind = 1 + fly(e, &s, &[pair], x, q, 2).2 as i32;
                    (hurt, wall, _) = fly(e, &s, &turns[i..], x, q, 16);
                }
                let far = (p[0] - q[0]).abs().max((p[1] - q[1]).abs());
                let (n, hit) = if far <= 7 { quick(own, p, true) } else { (0, 0) };
                let stood = far <= 7 && (if p == me.pos { n > 0 } else { quick(RawTurn::IDLE, me.pos, false).0 > 0 });
                let (mut any, mut open) = (n > 0, n > 0);
                if far <= 7 && me.cd_move == 0 && !any {
                    for d in 0..8u8 {
                        let v = DIR_VEC[d as usize];
                        let g = RawTurn { mv: DirIn::Dir(d), ..RawTurn::IDLE };
                        let w = [me.pos[0] + v[0], me.pos[1] + v[1]];
                        if to(g) != w || quick(g, w, false).0 == 0 { continue; }
                        open = true;
                        any |= hid(w);
                    }
                }
                let b = |k: &str| head["bots"][x][k].as_str().unwrap_or("?").replace(' ', "_");
                out += &format!("{} {game} {} {} {} {far} {} {kind} {} {} {} {} {} {} {n} {hit}\n", head["map"].as_str().unwrap(), b("name"), b("version"), s.tick, if seen < 0 { 999 } else { s.tick - seen }, hurt as u8, wall as u8, (n > 0) as u8, stood as u8, any as u8, open as u8);
            }
            e.step(&mut s, &turns[i]);
        }
        print!("{out}");
    }); });
}
