//! attacks: every shot and frost burst in a set of games, and what each did to its target
//! (coordinator Dec 20 05:17Z and 05:21Z: what songbird's attacks cost us, against our own lesson games).
//!
//!   attacks --list FILES.txt --us foot-soldier,field-marshal [--vs NAME] --csv OUT.csv [--ticks T.csv]
//!   attacks --az GAMES.az --map MAP --csv OUT.csv [--ticks T.csv]       (lesson games: seat 0 is "us")
//!   attacks --list FILES.txt --us ... --whatif HITS.txt --csv OUT.csv     (lines "GAME TICK")
//!
//! --csv, one line per attack: game, map, tick sent, side (us / them: who fired), kind (shot / frost),
//! target tile, the target fighter's tile and the shooter's at the start of that tick, whether the
//! target saw the shooter, chebyshev from the target's tile to the aimed tile, the target's step and
//! dash cooldowns, its state, the turn it sent that tick and the next (stay / step / dash, +attack),
//! whether its tile changed after 1 and 2 ticks, the target's own gun and frost cooldowns, both hp,
//! the area's radius (frost), whether it hit the target, hp it took (as dealt, power included) and,
//! for a shot, whether it hit after a bounce. Shots are tied to their hits by projectile id (the
//! engine emits a projectile's Hit right before its ProjectileEnd "hit"), bursts by area id.
//!
//! --ticks, one line per tick per fighter: game, map, tick, side, chebyshev distance, whether this
//! fighter sees the other, the other's gun ready, this fighter's step cooldown and state, the turn
//! it sent (stay / step / dash).
//!
//! --whatif: for each listed tick, the other fighter's shot fired that tick at us: our 8 steps on that
//! tick instead of the turn we sent (no attack), then we stand while the other plays its real turns,
//! until that shot ends. Per step, one digit: 0 blocked (the engine left us on our tile), 1 hit, 2 missed.
//! With --late: the turn we really sent on the firing tick, then the 8 steps on the tick after (8: the shot
//! had already ended on the firing tick).
use std::collections::HashMap;
use std::io::{Read, Write};
use victris_engine::azdata::GameLog;
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::rules::AttackKind;
use victris_engine::turn::{AttackIn, DirIn};
use victris_engine::{Engine, RawTurn};

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn read(path: &str) -> Option<String> {
    if path.ends_with(".gz") {
        let out = std::process::Command::new("gzip").arg("-dc").arg(path).output().ok()?;
        String::from_utf8(out.stdout).ok()
    } else {
        let mut s = String::new();
        std::fs::File::open(path).ok()?.read_to_string(&mut s).ok()?;
        Some(s)
    }
}

struct Shot {
    tick: i32,
    kind: &'static str,
    sh: usize,
    target: [i32; 2],
    v: victris_engine::state::Fighter,
    s: victris_engine::state::Fighter,
    sees: bool,
    radius: i32,
    hit: bool,
    dmg: i32,
    ricochet: bool,
}

fn act(e: &Engine, turns: &[[RawTurn; 2]], vi: usize, t: i32) -> String {
    let Some(tk) = turns.get(t as usize) else { return "-".into() };
    let rt = tk[vi];
    let mut v = if matches!(rt.dash, DirIn::Dir(_)) { "dash".to_string() } else if matches!(rt.mv, DirIn::Dir(_)) { "step".into() } else { "stay".into() };
    if let AttackIn::Named { attack, .. } = rt.attack {
        v.push('+');
        v.push_str(&e.rules.attacks[attack as usize].name);
    }
    v
}

fn game(e: &Engine, g: &str, seed: i64, turns: &[[RawTurn; 2]], x: usize, w: &mut impl Write, wt: &mut Option<std::io::BufWriter<std::fs::File>>) {
    let o = 1 - x;
    let gun = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Projectile { .. })).unwrap_or(0);
    let frost = e.rules.attacks.iter().position(|a| matches!(a.kind, AttackKind::Area { .. })).unwrap_or(0);
    let mut s = e.new_match(seed);
    let mut ev = Vec::new();
    let mut shots: Vec<Shot> = Vec::new();
    let mut by_proj: HashMap<u32, usize> = HashMap::new();
    let mut by_area: HashMap<u32, usize> = HashMap::new();
    let mut poss: Vec<[[i32; 2]; 2]> = Vec::new();
    for (k, tt) in turns.iter().enumerate() {
        if s.result.is_some() {
            break;
        }
        let tick = s.tick;
        let before = [s.fighters[0], s.fighters[1]];
        poss.push([s.fighters[0].pos, s.fighters[1].pos]);
        if let Some(wt) = wt.as_mut() {
            for i in 0..2 {
                let (a, b) = (&before[i], &before[1 - i]);
                writeln!(wt, "{},{},{},{},{},{},{},{},{:?},{}", g, e.map.name, tick, if i == x { "us" } else { "them" }, chebyshev(a.pos, b.pos), can_see(&e.rules, &e.map, a.pos, b.pos) as u8, (b.cd_attack[gun] == 0) as u8, a.cd_move, a.state, act(e, turns, i, k as i32).split('+').next().unwrap()).unwrap();
            }
        }
        e.step_events(&mut s, tt, &mut ev);
        let mut pending_hit: Option<(i32, bool)> = None;
        let mut last_area: Option<u32> = None;
        for v in &ev {
            match v {
                Event::ProjectileSpawn { projectile, owner, target, .. } if (1..=2).contains(owner) => {
                    let (sh, vi) = (*owner as usize - 1, 2 - *owner as usize);
                    by_proj.insert(*projectile, shots.len());
                    shots.push(Shot { tick, kind: "shot", sh, target: *target, v: before[vi], s: before[sh], sees: can_see(&e.rules, &e.map, before[vi].pos, before[sh].pos), radius: 0, hit: false, dmg: 0, ricochet: false });
                }
                Event::AreaSpawn { area, owner, attack, pos, radius, .. } if (1..=2).contains(owner) && matches!(e.rules.attacks[*attack as usize].kind, AttackKind::Area { .. }) => {
                    let (sh, vi) = (*owner as usize - 1, 2 - *owner as usize);
                    by_area.insert(*area, shots.len());
                    shots.push(Shot { tick, kind: "frost", sh, target: *pos, v: before[vi], s: before[sh], sees: can_see(&e.rules, &e.map, before[vi].pos, before[sh].pos), radius: *radius, hit: false, dmg: 0, ricochet: false });
                }
                Event::AreaExplode { area, .. } => last_area = Some(*area),
                Event::Hit { attacker, target, attack, damage, ricochet } if attacker != target && (1..=2).contains(attacker) && (1..=2).contains(target) => match e.rules.attacks[*attack as usize].kind {
                    AttackKind::Projectile { .. } => pending_hit = Some((*damage, *ricochet)),
                    AttackKind::Area { .. } => {
                        if let Some(i) = last_area.and_then(|a| by_area.get(&a)) {
                            shots[*i].hit = true;
                            shots[*i].dmg += *damage;
                        }
                    }
                    _ => {}
                },
                Event::ProjectileEnd { projectile, reason, .. } => {
                    if *reason == "hit" {
                        if let (Some((d, ric)), Some(i)) = (pending_hit.take(), by_proj.get(projectile)) {
                            shots[*i].hit = true;
                            shots[*i].dmg += d;
                            shots[*i].ricochet = ric;
                        }
                    }
                    pending_hit = None;
                }
                _ => {}
            }
        }
    }
    for a in &shots {
        let vi = 1 - a.sh;
        let p0 = poss.get(a.tick as usize).map(|p| p[vi]);
        let moved = |k: usize| match (p0, poss.get(a.tick as usize + k)) {
            (Some(p), Some(q)) => (p != q[vi]) as u8,
            _ => 9,
        };
        writeln!(
            w,
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{:?},{},{},{},{},{},{},{},{},{},{},{},{}",
            g, e.map.name, a.tick, if a.sh == o { "them" } else { "us" }, a.kind, a.target[0], a.target[1], a.v.pos[0], a.v.pos[1], a.s.pos[0], a.s.pos[1], a.sees as u8,
            chebyshev(a.target, a.v.pos), a.v.cd_move, a.v.cd_dash, a.v.state, act(e, turns, vi, a.tick), act(e, turns, vi, a.tick + 1), moved(1), moved(2),
            a.v.cd_attack[gun], a.v.cd_attack[frost], a.v.hp, a.s.hp, a.radius, a.hit as u8, a.dmg, a.ricochet as u8
        )
        .unwrap();
    }
}

/// Our 8 steps at `tick` against the other's shot fired that tick: 0 blocked, 1 hit, 2 missed.
fn whatif(e: &Engine, seed: i64, turns: &[[RawTurn; 2]], x: usize, tick: i32, late: bool) -> Vec<u8> {
    let o = 1 - x;
    let mut s = e.new_match(seed);
    for tt in turns.iter().take(tick as usize) {
        e.step(&mut s, tt);
    }
    // late: the turn we really sent on the firing tick, and the 8 steps on the tick after it
    let mut pre_id = None;
    let mut pre_ev = Vec::new();
    if late {
        e.step_events(&mut s, &turns[tick as usize], &mut pre_ev);
        pre_id = pre_ev.iter().find_map(|v| match v {
            Event::ProjectileSpawn { projectile, owner, .. } if *owner as usize == o + 1 => Some(*projectile),
            _ => None,
        });
        if pre_ev.iter().any(|v| matches!(v, Event::ProjectileEnd { projectile, .. } if Some(*projectile) == pre_id)) {
            return vec![8; 8];
        }
    }
    let at = tick as usize + late as usize;
    let mut out = Vec::new();
    for dir in 0..8u8 {
        let mut s1 = s.clone();
        let Some(tt) = turns.get(at) else { return vec![9; 8] };
        let mut both = *tt;
        both[x] = RawTurn::step(dir);
        let mut ev = Vec::new();
        e.step_events(&mut s1, &both, &mut ev);
        let moved = s1.fighters[x].pos != s.fighters[x].pos;
        let id = if late { pre_id } else { ev.iter().find_map(|v| match v {
            Event::ProjectileSpawn { projectile, owner, .. } if *owner as usize == o + 1 => Some(*projectile),
            _ => None,
        }) };
        if !moved {
            out.push(0);
            continue;
        }
        let Some(id) = id else {
            out.push(2);
            continue;
        };
        let mut res = 2u8;
        let mut done = false;
        let check = |ev: &[Event], res: &mut u8, done: &mut bool| {
            let mut pend = false;
            for v in ev {
                match v {
                    Event::Hit { target, attack, .. } if *target as usize == x + 1 && matches!(e.rules.attacks[*attack as usize].kind, AttackKind::Projectile { .. }) => pend = true,
                    Event::ProjectileEnd { projectile, reason, .. } => {
                        if *projectile == id {
                            *done = true;
                            if *reason == "hit" && pend {
                                *res = 1;
                            }
                        }
                        pend = false;
                    }
                    _ => {}
                }
            }
        };
        check(&ev, &mut res, &mut done);
        let mut k = at + 1;
        while !done && s1.result.is_none() && k < turns.len() && k < tick as usize + 12 {
            let mut both = turns[k];
            both[x] = RawTurn::IDLE;
            ev.clear();
            e.step_events(&mut s1, &both, &mut ev);
            check(&ev, &mut res, &mut done);
            k += 1;
        }
        out.push(res);
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let us: Vec<String> = arg(&args, "--us").unwrap_or_else(|| "foot-soldier,field-marshal".into()).split(',').map(str::to_string).collect();
    let vs = arg(&args, "--vs");
    let csv = arg(&args, "--csv").expect("--csv OUT.csv");
    let mut w = std::io::BufWriter::new(std::fs::File::create(&csv).expect("--csv"));
    let mut wt = arg(&args, "--ticks").map(|p| std::io::BufWriter::new(std::fs::File::create(p).expect("--ticks")));
    let wi: Option<HashMap<String, Vec<i32>>> = arg(&args, "--whatif").map(|p| {
        let mut m: HashMap<String, Vec<i32>> = HashMap::new();
        for l in std::fs::read_to_string(p).expect("--whatif").lines() {
            let v: Vec<&str> = l.split_whitespace().collect();
            if v.len() >= 2 {
                m.entry(v[0].into()).or_default().push(v[1].parse().unwrap());
            }
        }
        m
    });
    if wi.is_some() {
        writeln!(w, "g,t,steps").unwrap();
    } else {
        writeln!(w, "g,map,t,side,kind,tx,ty,vx,vy,sx,sy,sees,dist,cd_move,cd_dash,vstate,act0,act1,moved1,moved2,vgun,vfrost,vhp,shp,radius,hit,dmg,ricochet").unwrap();
    }
    if let Some(wt) = wt.as_mut() {
        writeln!(wt, "g,map,t,side,dist,sees,ogun_ready,cd_move,state,act").unwrap();
    }
    let late = args.iter().any(|a| a == "--late");
    let mut used = 0usize;
    if let Some(az) = arg(&args, "--az") {
        let map = arg(&args, "--map").expect("--map");
        let e = Engine::shipped(&map);
        let bytes = std::fs::read(&az).expect("--az");
        let stem = std::path::Path::new(&az).file_stem().unwrap().to_string_lossy().to_string();
        for (i, gl) in GameLog::read_all(&bytes).iter().enumerate() {
            let turns: Vec<[RawTurn; 2]> = gl.ticks.iter().map(|t| t.turns).collect();
            game(&e, &format!("{stem}-{i}"), gl.seed, &turns, 0, &mut w, &mut wt);
            used += 1;
        }
    } else {
        let list = arg(&args, "--list").expect("--list FILES.txt");
        let files: Vec<String> = std::fs::read_to_string(&list).expect("--list").lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();
        for f in &files {
            let g = std::path::Path::new(f).file_name().unwrap().to_string_lossy().replace(".jsonl.gz", "").replace(".jsonl", "");
            if wi.as_ref().is_some_and(|m| !m.contains_key(&g)) {
                continue;
            }
            let Some(text) = read(f) else { continue };
            let Ok(r) = parse_replay(&text) else { continue };
            let name = |x: usize| r.bots.get(x).cloned().unwrap_or_default();
            let Some(x) = (0..2).find(|&x| us.contains(&name(x))) else { continue };
            if vs.as_ref().is_some_and(|v| *v != name(1 - x)) {
                continue;
            }
            used += 1;
            let turns: Vec<[RawTurn; 2]> = r.ticks.iter().map(|t| t.turns).collect();
            if let Some(m) = &wi {
                for t in &m[&g] {
                    let res = whatif(&r.engine, r.seed, &turns, x, *t, late);
                    writeln!(w, "{},{},{}", g, t, res.iter().map(|v| v.to_string()).collect::<String>()).unwrap();
                }
            } else {
                game(&r.engine, &g, r.seed, &turns, x, &mut w, &mut wt);
            }
        }
    }
    eprintln!("attacks: {used} games");
}
