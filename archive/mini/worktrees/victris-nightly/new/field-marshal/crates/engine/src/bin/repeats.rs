//! repeats: how often a fight situation from one game comes up again in others (the owner Dec 20 18:29Z:
//! a store of pre-solved situations is only useful if live situations are found in it).
//!
//!   repeats --list FILES.txt --us foot-soldier,field-marshal --csv OUT.csv
//!
//! One line per tick where our fighter sees the other (both alive): three keys of the situation,
//! relative to the fight, not the map, the same under the 8 rotations and mirror images:
//!   k1: where the other stands from us, both sides' step / dash / gun / frost / repulsor cooldowns,
//!       states (idle, dashing, ...) and power; no hp
//!   k2: k1 + every shot and frost in flight (where, which way, how far left, whose)
//!   k3: k2 + the walls in the 7 x 7 tiles around each fighter (so the map counts only by its walls)
use std::hash::{Hash, Hasher};
use std::io::{Read, Write};
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
use victris_engine::rules::AttackKind;
use victris_engine::state::State;
use victris_engine::Engine;

fn arg(a: &[String], n: &str) -> Option<String> {
    a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).cloned()
}

fn read(path: &str) -> Option<String> {
    if path.ends_with(".gz") {
        String::from_utf8(std::process::Command::new("gzip").arg("-dc").arg(path).output().ok()?.stdout).ok()
    } else {
        let mut s = String::new();
        std::fs::File::open(path).ok()?.read_to_string(&mut s).ok()?;
        Some(s)
    }
}

/// the 8 symmetries of the square
fn tf(t: usize, v: [i32; 2]) -> [i32; 2] {
    let [x, y] = v;
    let r = match t & 3 { 0 => [x, y], 1 => [-y, x], 2 => [-x, -y], _ => [y, -x] };
    if t & 4 != 0 { [-r[0], r[1]] } else { r }
}

fn sign(v: i32) -> i32 { v.signum() }

fn keys(e: &Engine, s: &State, us: usize, idx: [usize; 3]) -> [u64; 3] {
    let o = 1 - us;
    let (a, b) = (&s.fighters[us], &s.fighters[o]);
    let me = |f: &victris_engine::state::Fighter| {
        vec![f.cd_move, f.cd_dash, f.cd_attack[idx[0]], f.cd_attack[idx[1]], f.cd_attack[idx[2]], f.state as i32, (f.state_end - s.tick).max(0),
             (f.power_until != victris_engine::state::NO_BUFF && f.power_until >= s.tick) as i32]
    };
    let mut best: [Option<Vec<i32>>; 3] = [None, None, None];
    for t in 0..8 {
        let mut v1 = Vec::with_capacity(24);
        let off = tf(t, [b.pos[0] - a.pos[0], b.pos[1] - a.pos[1]]);
        v1.extend(off);
        v1.extend(me(a));
        v1.extend(me(b));
        let mut v2 = v1.clone();
        let mut shots: Vec<[i32; 8]> = s.projectiles().iter().map(|p| {
            let r = tf(t, [p.pos[0] - a.pos[0], p.pos[1] - a.pos[1]]);
            let d = tf(t, [sign(p.target[0] - p.origin[0]), sign(p.target[1] - p.origin[1])]);
            [(p.owner as usize == us) as i32, p.attack as i32, r[0], r[1], d[0], d[1], p.max_travel - p.traveled, p.bounces_left]
        }).collect();
        shots.sort();
        let mut areas: Vec<[i32; 5]> = s.areas().iter().map(|x| {
            let r = tf(t, [x.pos[0] - a.pos[0], x.pos[1] - a.pos[1]]);
            [(x.owner as usize == us) as i32, r[0], r[1], x.explodes_tick - s.tick, x.radius]
        }).collect();
        areas.sort();
        v2.push(-999);
        for x in &shots { v2.extend(x) }
        v2.push(-998);
        for x in &areas { v2.extend(x) }
        let mut v3 = v2.clone();
        v3.push(-997);
        for c in [a.pos, b.pos] {
            let mut bits: u64 = 0;
            let mut k = 0;
            for dy in -3..=3 {
                for dx in -3..=3 {
                    // the tile that lands at (dx, dy) after the symmetry: undo t on (dx, dy)
                    let mut src = [0, 0];
                    for u in 0..8 {
                        if tf(t, [dx, dy]) == [dx, dy] && u == 0 { }
                        let _ = u;
                    }
                    // find the source offset q with tf(t, q) == (dx, dy)
                    'f: for qy in -3..=3 {
                        for qx in -3..=3 {
                            if tf(t, [qx, qy]) == [dx, dy] { src = [qx, qy]; break 'f; }
                        }
                    }
                    let p = [c[0] + src[0], c[1] + src[1]];
                    if !e.map.in_bounds(p) || e.map.is_wall(p) { bits |= 1 << k; }
                    k += 1;
                }
            }
            v3.push((bits & 0xffff_ffff) as i32);
            v3.push((bits >> 32) as i32);
        }
        for (i, v) in [v1, v2, v3].into_iter().enumerate() {
            if best[i].as_ref().map(|b| v < *b).unwrap_or(true) { best[i] = Some(v) }
        }
    }
    let h = |v: &Vec<i32>| { let mut x = std::collections::hash_map::DefaultHasher::new(); v.hash(&mut x); x.finish() };
    [h(best[0].as_ref().unwrap()), h(best[1].as_ref().unwrap()), h(best[2].as_ref().unwrap())]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let us_names: Vec<String> = arg(&args, "--us").unwrap_or_else(|| "foot-soldier,field-marshal".into()).split(',').map(str::to_string).collect();
    let mut w = std::io::BufWriter::new(std::fs::File::create(arg(&args, "--csv").expect("--csv")).unwrap());
    writeln!(w, "g,map,opp,t,dist,k1,k2,k3").unwrap();
    let mut used = 0;
    for f in std::fs::read_to_string(arg(&args, "--list").expect("--list")).unwrap().lines().map(str::trim).filter(|l| !l.is_empty()) {
        let Some(text) = read(f) else { continue };
        let Ok(r) = parse_replay(&text) else { continue };
        let Some(us) = (0..2).find(|&x| us_names.contains(&r.bots[x])) else { continue };
        let e = &r.engine;
        let find = |k: fn(&AttackKind) -> bool| e.rules.attacks.iter().position(|a| k(&a.kind)).unwrap_or(0);
        let idx = [find(|k| matches!(k, AttackKind::Projectile { .. })), find(|k| matches!(k, AttackKind::Area { .. })), find(|k| matches!(k, AttackKind::Burst { .. }))];
        let g = std::path::Path::new(f).file_name().unwrap().to_string_lossy().replace(".jsonl.gz", "").replace(".jsonl", "");
        let mut s = e.new_match(r.seed);
        for tt in &r.ticks {
            if s.result.is_some() { break }
            let (a, b) = (&s.fighters[us], &s.fighters[1 - us]);
            if a.alive && b.alive && can_see(&e.rules, &e.map, a.pos, b.pos) {
                let k = keys(e, &s, us, idx);
                let d = (a.pos[0] - b.pos[0]).abs().max((a.pos[1] - b.pos[1]).abs());
                writeln!(w, "{},{},{},{},{},{:x},{:x},{:x}", g, e.map.name, r.bots[1 - us], s.tick, d, k[0], k[1], k[2]).unwrap();
            }
            e.step(&mut s, &tt.turns);
        }
        used += 1;
    }
    eprintln!("repeats: {used} games");
}
