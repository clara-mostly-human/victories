//! stepin: the step-in shot (step from 3 tiles to 2 and fire at the other's tile in the same tick, the
//! shot landing that tick, since movement resolves before attacks), its chances and what came of it
//! (coordinator Dec 20 05:45Z).
//!
//!   stepin --list FILES.txt --us foot-soldier,field-marshal [--vs NAME] --csv OUT.csv
//!   stepin --az GAMES.az --map MAP --csv OUT.csv            (lesson games: seat 0 is "us")
//!
//! One line per tick per shooter where the chance can arise: the shooter's gun and step ready, both
//! fighters Idle, chebyshev 3 between them. `opp`: some step of the shooter's, with a shot at the
//! other's tile, lands on the other this tick if the other stands (engine replay of the 8 steps).
//! `taken`: the shooter really sent a step with a shot at the other's tile; `landed`: its shot hit
//! the other on this tick. `sent`: what it really sent (step+shot, shot from standing, shot elsewhere,
//! stay, step closer / away / aside, dash, frost, repulsor). The state at the tick's start: the
//! shooter's hp lead, the other's gun / frost / repulsor / dash ready, the shooter's frost /
//! repulsor / dash ready, who is powered, whether the other fired its gun in the last 2 ticks;
//! and the shooter's hp lead 6 and 12 ticks later (or at the game's end).
use std::io::{Read, Write};
use victris_engine::azdata::GameLog;
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::replay::parse_replay;
use victris_engine::rules::AttackKind;
use victris_engine::state::FState;
use victris_engine::turn::{AttackIn, DirIn, TargetIn};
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

fn game(e: &Engine, g: &str, seed: i64, turns: &[[RawTurn; 2]], x: usize, w: &mut impl Write) {
    let find = |f: fn(&AttackKind) -> bool| e.rules.attacks.iter().position(|a| f(&a.kind));
    let gun = find(|k| matches!(k, AttackKind::Projectile { .. })).unwrap_or(0);
    let frost = find(|k| matches!(k, AttackKind::Area { .. })).unwrap_or(0);
    let rep = find(|k| matches!(k, AttackKind::Burst { .. })).unwrap_or(0);
    let mut s = e.new_match(seed);
    let mut states = Vec::new();
    let mut last_fire = [i32::MIN / 2; 2];
    let mut fires: Vec<[i32; 2]> = Vec::new();
    let mut landed_at: Vec<[bool; 2]> = Vec::new();
    let mut ev = Vec::new();
    for tt in turns {
        if s.result.is_some() {
            break;
        }
        states.push(s.clone());
        fires.push(last_fire);
        e.step_events(&mut s, tt, &mut ev);
        let mut land = [false; 2];
        let mut pend: Option<usize> = None;
        for v in &ev {
            match v {
                Event::Attack { fighter, attack, .. } if *attack as usize == gun && (1..=2).contains(fighter) => last_fire[*fighter as usize - 1] = s.tick - 1,
                Event::Hit { attacker, target, attack, .. } if *attack as usize == gun && attacker != target && (1..=2).contains(attacker) => pend = Some(*attacker as usize - 1),
                Event::ProjectileEnd { reason, .. } => {
                    if *reason == "hit" {
                        if let Some(a) = pend {
                            land[a] = true;
                        }
                    }
                    pend = None;
                }
                _ => {}
            }
        }
        landed_at.push(land);
    }
    states.push(s.clone());
    let n = states.len() - 1;
    let lead = |k: usize, sh: usize| states[k.min(n)].fighters[sh].hp - states[k.min(n)].fighters[1 - sh].hp;
    for k in 0..n {
        let st = &states[k];
        for sh in 0..2 {
            let vi = 1 - sh;
            let (a, b) = (&st.fighters[sh], &st.fighters[vi]);
            if a.cd_attack[gun] != 0 || a.cd_move != 0 || a.state != FState::Idle || b.state != FState::Idle || !a.alive || !b.alive || chebyshev(a.pos, b.pos) != 3 {
                continue;
            }
            // the chance: some step + shot at the other's tile lands this tick if the other stands
            let mut opp = false;
            for dir in 0..8u8 {
                let mut s1 = st.clone();
                let mut both = [RawTurn::IDLE; 2];
                both[sh] = RawTurn::step(dir).with_attack(gun as u8, b.pos);
                let mut ev = Vec::new();
                e.step_events(&mut s1, &both, &mut ev);
                if s1.fighters[sh].pos == a.pos {
                    continue;
                }
                let mut pend = false;
                for v in &ev {
                    match v {
                        Event::Hit { attacker, attack, .. } if *attack as usize == gun && *attacker as usize == sh + 1 => pend = true,
                        Event::ProjectileEnd { reason, .. } => {
                            if *reason == "hit" && pend {
                                opp = true;
                            }
                            pend = false;
                        }
                        _ => {}
                    }
                }
                if opp {
                    break;
                }
            }
            let rt = turns[k][sh];
            let moved_dir = matches!(rt.mv, DirIn::Dir(_));
            let after = &states[k + 1].fighters[sh];
            let shot_at = match rt.attack {
                AttackIn::Named { attack, target: TargetIn::Tile(t) } if attack as usize == gun => Some(t),
                _ => None,
            };
            let named = match rt.attack {
                AttackIn::Named { attack, .. } => Some(attack as usize),
                _ => None,
            };
            let sent = if matches!(rt.dash, DirIn::Dir(_)) {
                "dash".to_string()
            } else if let Some(t) = shot_at {
                match (t == b.pos, moved_dir) {
                    (true, true) => "step+shot at its tile".into(),
                    (true, false) => "shot from standing".into(),
                    (false, true) => "step+shot elsewhere".into(),
                    (false, false) => "shot elsewhere from standing".into(),
                }
            } else if named == Some(frost) {
                "frost".into()
            } else if named == Some(rep) {
                "repulsor".into()
            } else if moved_dir {
                let d1 = chebyshev(after.pos, states[k + 1].fighters[vi].pos);
                (if d1 < 3 { "step closer" } else if d1 > 3 { "step away" } else { "step aside" }).into()
            } else {
                "stay".into()
            };
            let taken = sent == "step+shot at its tile";
            let pw = |f: &victris_engine::state::Fighter| (f.power_until != victris_engine::state::NO_BUFF && f.power_until > st.tick) as u8;
            writeln!(
                w,
                "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                g, e.map.name, st.tick, if sh == x { "us" } else { "them" }, opp as u8, taken as u8, (taken && landed_at[k][sh]) as u8, sent,
                lead(k, sh), lead(k + 6, sh), lead(k + 12, sh),
                (b.cd_attack[gun] == 0) as u8, (b.cd_attack[frost] == 0) as u8, (b.cd_attack[rep] == 0) as u8, (b.cd_dash == 0) as u8,
                (a.cd_attack[frost] == 0) as u8, (a.cd_attack[rep] == 0) as u8, (a.cd_dash == 0) as u8, pw(a), pw(b),
                (st.tick - fires[k][vi] <= 2) as u8
            )
            .unwrap();
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let us: Vec<String> = arg(&args, "--us").unwrap_or_else(|| "foot-soldier,field-marshal".into()).split(',').map(str::to_string).collect();
    let vs = arg(&args, "--vs");
    let mut w = std::io::BufWriter::new(std::fs::File::create(arg(&args, "--csv").expect("--csv")).expect("--csv"));
    writeln!(w, "g,map,t,side,opp,taken,landed,sent,lead,lead6,lead12,tgun,tfrost,trep,tdash,sfrost,srep,sdash,spow,tpow,tfired2").unwrap();
    let mut used = 0usize;
    if let Some(az) = arg(&args, "--az") {
        let e = Engine::shipped(&arg(&args, "--map").expect("--map"));
        let bytes = std::fs::read(&az).expect("--az");
        let stem = std::path::Path::new(&az).file_stem().unwrap().to_string_lossy().to_string();
        for (i, gl) in GameLog::read_all(&bytes).iter().enumerate() {
            let turns: Vec<[RawTurn; 2]> = gl.ticks.iter().map(|t| t.turns).collect();
            game(&e, &format!("{stem}-{i}"), gl.seed, &turns, 0, &mut w);
            used += 1;
        }
    } else {
        let list = arg(&args, "--list").expect("--list");
        for f in std::fs::read_to_string(&list).expect("--list").lines().map(str::trim).filter(|l| !l.is_empty()) {
            let Some(text) = read(f) else { continue };
            let Ok(r) = parse_replay(&text) else { continue };
            let name = |x: usize| r.bots.get(x).cloned().unwrap_or_default();
            let Some(x) = (0..2).find(|&x| us.contains(&name(x))) else { continue };
            if vs.as_ref().is_some_and(|v| *v != name(1 - x)) {
                continue;
            }
            let g = std::path::Path::new(f).file_name().unwrap().to_string_lossy().replace(".jsonl.gz", "").replace(".jsonl", "");
            let turns: Vec<[RawTurn; 2]> = r.ticks.iter().map(|t| t.turns).collect();
            game(&r.engine, &g, r.seed, &turns, x, &mut w);
            used += 1;
        }
    }
    eprintln!("stepin: {used} games");
}
