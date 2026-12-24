//! exact: the exact worth of a real position over a growing number of ticks, both players moving at
//! once (the owner Dec 20 17:14-17:25Z). Offline measurement only.
//!
//!   exact --replay FILE.jsonl.gz --tick T [--us foot-soldier,field-marshal] [--max 15] [--stop-s 3600]
//!
//! From the state at the start of tick T it solves the game d ticks deep for d = 1, 2, ...: at every
//! situation each side picks from its real options (stay or one of 8 steps, each with no attack, a
//! shot at the other's tile or one of its 8 neighbours, a frost at its tile, the repulsor; or one of
//! 8 dashes), options that do the same thing are merged, the payoff table of the two sides' options
//! is solved exactly (the best odds for both, a linear program), and the worth at the end of the
//! last tick is our hp minus theirs (a kill is worth 200). Identical situations are solved once
//! (stored by a 128-bit key of everything in the state but ids). Stops after a depth that took more
//! than --stop-s / growth seconds, so the next one would take over --stop-s.
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::io::Read;
use std::time::Instant;
use victris_engine::replay::parse_replay;
use victris_engine::rules::AttackKind;
use victris_engine::state::{FState, State};
use victris_engine::{Engine, RawTurn};

fn arg(a: &[String], n: &str) -> Option<String> {
    a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).cloned()
}

fn key(s: &State, low: i32) -> (u64, u64) {
    let mut out = [0u64; 2];
    for (salt, o) in out.iter_mut().enumerate() {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (salt as u64 * 0x9E37_79B9_7F4A_7C15).hash(&mut h);
        s.tick.hash(&mut h);
        for f in &s.fighters {
            f.pos.hash(&mut h);
            (if f.hp <= low { f.hp } else { -1 }).hash(&mut h);
            (f.state as u8).hash(&mut h);
            (f.state_end - s.tick).hash(&mut h);
            (f.cd_move, f.cd_dash, f.cd_shout, f.cd_attack, f.ticks_outside, f.invulnerable, f.alive, f.power_until).hash(&mut h);
        }
        for p in s.projectiles() {
            (p.owner, p.attack, p.origin, p.target, p.traveled, p.max_travel, p.pos, p.exact_pos, p.speed, p.damage, p.bounces_left).hash(&mut h);
        }
        for a in s.areas() {
            (a.owner, a.attack, a.pos, a.origin, a.launched_tick, a.explodes_tick, a.radius, a.damage, a.slow).hash(&mut h);
        }
        for p in &s.pads {
            (p.available, p.respawn_tick).hash(&mut h);
        }
        (s.zone_radius, s.result.map(|r| (r.winner, r.final_tick))).hash(&mut h);
        *o = h.finish();
    }
    (out[0], out[1])
}

struct Solver<'a> {
    e: &'a Engine,
    us: usize,
    gun: u8,
    frost: u8,
    rep: u8,
    memo: HashMap<(u64, u64, u8), f32>,
    /// hp is part of a situation only at or under this (a kill can happen); else situations with
    /// the same tiles and cooldowns but other hp are one, and stored worths are hp CHANGES
    low: i32,
    steps: u64,
    lps: u64,
    opts_sum: [u64; 2],
}

impl<'a> Solver<'a> {
    fn worth(&self, s: &State) -> f32 {
        let (a, b) = (&s.fighters[self.us], &s.fighters[1 - self.us]);
        let mut v = (a.hp - b.hp) as f32;
        if !b.alive || b.state == FState::Dead { v += 200.0 }
        if !a.alive || a.state == FState::Dead { v -= 200.0 }
        v
    }

    /// side's distinct options here (merged when they leave the same state against three probes)
    fn options(&mut self, s: &State, side: usize) -> Vec<RawTurn> {
        let o = s.fighters[1 - side].pos;
        let mut cand = Vec::with_capacity(120);
        for m in std::iter::once(RawTurn::IDLE).chain((0..8u8).map(RawTurn::step)) {
            cand.push(m);
            cand.push(m.with_attack(self.gun, o));
            for d in [[-1, -1], [0, -1], [1, -1], [-1, 0], [1, 0], [-1, 1], [0, 1], [1, 1]] {
                cand.push(m.with_attack(self.gun, [o[0] + d[0], o[1] + d[1]]));
            }
            cand.push(m.with_attack(self.frost, o));
            cand.push(m.with_burst(self.rep));
        }
        for d in 0..8u8 {
            cand.push(RawTurn::dash(d));
        }
        let probes = [RawTurn::IDLE, RawTurn::step(0), RawTurn::step(4)];
        let mut seen: Vec<[(u64, u64); 3]> = Vec::new();
        let mut out = Vec::new();
        for c in cand {
            let mut ks = [(0, 0); 3];
            for (j, p) in probes.iter().enumerate() {
                let mut t = [RawTurn::IDLE; 2];
                t[side] = c;
                t[1 - side] = *p;
                let mut x = *s;
                self.e.step(&mut x, &t);
                self.steps += 1;
                ks[j] = key(&x, i32::MAX);
            }
            if !seen.contains(&ks) {
                seen.push(ks);
                out.push(c);
            }
        }
        self.opts_sum[side] += out.len() as u64;
        out
    }

    fn value(&mut self, s: &State, d: u8) -> f32 {
        if d == 0 || s.result.is_some() {
            return self.worth(s);
        }
        // stored worth is relative: the change in (our hp - theirs) from here on
        let here = self.worth(s);
        let k = key(s, self.low);
        if let Some(v) = self.memo.get(&(k.0, k.1, d)) {
            return here + *v;
        }
        let a = self.options(s, self.us);
        let b = self.options(s, 1 - self.us);
        let mut m = vec![vec![0f32; b.len()]; a.len()];
        for (i, ta) in a.iter().enumerate() {
            for (j, tb) in b.iter().enumerate() {
                let mut t = [RawTurn::IDLE; 2];
                t[self.us] = *ta;
                t[1 - self.us] = *tb;
                let mut x = *s;
                self.e.step(&mut x, &t);
                self.steps += 1;
                m[i][j] = self.value(&x, d - 1);
            }
        }
        let (v, _) = solve(&m);
        self.lps += 1;
        self.memo.insert((k.0, k.1, d), v - here);
        v
    }
}

/// The value of the matrix game (row player maximizes) and the row player's best odds.
fn solve(m: &[Vec<f32>]) -> (f32, Vec<f64>) {
    let n = m.len();
    let k = m[0].len();
    // a saddle point: maximin == minimax
    let maximin = m.iter().map(|r| r.iter().cloned().fold(f32::INFINITY, f32::min)).fold(f32::NEG_INFINITY, f32::max);
    let minimax = (0..k).map(|j| m.iter().map(|r| r[j]).fold(f32::NEG_INFINITY, f32::max)).fold(f32::INFINITY, f32::min);
    if maximin == minimax {
        let i = m.iter().position(|r| r.iter().cloned().fold(f32::INFINITY, f32::min) == maximin).unwrap();
        let mut x = vec![0.0; n];
        x[i] = 1.0;
        return (maximin, x);
    }
    // drop weakly dominated rows and columns (the value is unchanged)
    let mut rows: Vec<usize> = (0..n).collect();
    let mut cols: Vec<usize> = (0..k).collect();
    loop {
        let mut changed = false;
        let mut keep = Vec::new();
        for (ii, &i) in rows.iter().enumerate() {
            let dom = rows.iter().enumerate().any(|(jj, &j)| {
                jj != ii && cols.iter().all(|&c| m[j][c] >= m[i][c]) && (cols.iter().any(|&c| m[j][c] > m[i][c]) || jj < ii)
            });
            if !dom { keep.push(i) } else { changed = true }
        }
        rows = keep;
        let mut keep = Vec::new();
        for (ii, &i) in cols.iter().enumerate() {
            let dom = cols.iter().enumerate().any(|(jj, &j)| {
                jj != ii && rows.iter().all(|&r| m[r][j] <= m[r][i]) && (rows.iter().any(|&r| m[r][j] < m[r][i]) || jj < ii)
            });
            if !dom { keep.push(i) } else { changed = true }
        }
        cols = keep;
        if !changed { break }
    }
    let (n2, k2) = (rows.len(), cols.len());
    let lo = rows.iter().flat_map(|&r| cols.iter().map(move |&c| m[r][c])).fold(f32::INFINITY, f32::min) as f64;
    let shift = 1.0 - lo;
    // max sum y s.t. M' y <= 1, y >= 0 (M' > 0); tableau rows = n2 constraints, cols = k2 + n2 slacks
    let w = k2 + n2 + 1;
    let mut t = vec![0f64; (n2 + 1) * w];
    let mut basis: Vec<usize> = (k2..k2 + n2).collect();
    for (ri, &r) in rows.iter().enumerate() {
        for (ci, &c) in cols.iter().enumerate() {
            t[ri * w + ci] = m[r][c] as f64 + shift;
        }
        t[ri * w + k2 + ri] = 1.0;
        t[ri * w + w - 1] = 1.0;
    }
    for ci in 0..k2 {
        t[n2 * w + ci] = -1.0;
    }
    for _ in 0..10_000 {
        // entering: most negative reduced cost (Bland on ties)
        let mut ent = None;
        let mut best = -1e-12;
        for c in 0..w - 1 {
            if t[n2 * w + c] < best {
                best = t[n2 * w + c];
                ent = Some(c);
            }
        }
        let Some(e) = ent else { break };
        let mut lv = None;
        let mut ratio = f64::INFINITY;
        for r in 0..n2 {
            let a = t[r * w + e];
            if a > 1e-12 {
                let q = t[r * w + w - 1] / a;
                if q < ratio - 1e-12 {
                    ratio = q;
                    lv = Some(r);
                }
            }
        }
        let Some(l) = lv else { break };
        let p = t[l * w + e];
        for c in 0..w {
            t[l * w + c] /= p;
        }
        for r in 0..=n2 {
            if r != l {
                let f = t[r * w + e];
                if f != 0.0 {
                    for c in 0..w {
                        t[r * w + c] -= f * t[l * w + c];
                    }
                }
            }
        }
        basis[l] = e;
    }
    let sum_y = t[n2 * w + w - 1];
    let v = 1.0 / sum_y - shift;
    let mut x = vec![0.0; n];
    for (ri, &r) in rows.iter().enumerate() {
        x[r] = t[n2 * w + k2 + ri] / sum_y;
    }
    (v as f32, x)
}

fn describe(t: &RawTurn) -> String {
    use victris_engine::turn::{AttackIn, DirIn, TargetIn};
    let dirs = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    let mut s = match (t.mv, t.dash) {
        (_, DirIn::Dir(d)) => format!("dash {}", dirs.get(d as usize).unwrap_or(&"?")),
        (DirIn::Dir(d), _) => format!("step {}", dirs.get(d as usize).unwrap_or(&"?")),
        _ => "stay".into(),
    };
    if let AttackIn::Named { attack, target } = t.attack {
        match target {
            TargetIn::Tile(p) => s += &format!(" +attack{attack}@{},{}", p[0], p[1]),
            _ => s += &format!(" +attack{attack}"),
        }
    }
    s
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let file = arg(&args, "--replay").expect("--replay");
    let tick: i32 = arg(&args, "--tick").expect("--tick").parse().unwrap();
    let us_names: Vec<String> = arg(&args, "--us").unwrap_or_else(|| "foot-soldier,field-marshal".into()).split(',').map(str::to_string).collect();
    let maxd: u8 = arg(&args, "--max").map(|v| v.parse().unwrap()).unwrap_or(15);
    let low: i32 = arg(&args, "--low").map(|v| v.parse().unwrap()).unwrap_or(48);
    let stop_s: f64 = arg(&args, "--stop-s").map(|v| v.parse().unwrap()).unwrap_or(3600.0);
    let text = if file.ends_with(".gz") {
        String::from_utf8(std::process::Command::new("gzip").arg("-dc").arg(&file).output().unwrap().stdout).unwrap()
    } else {
        let mut s = String::new();
        std::fs::File::open(&file).unwrap().read_to_string(&mut s).unwrap();
        s
    };
    let r = parse_replay(&text).expect("replay");
    let e = &r.engine;
    let us = (0..2).find(|&x| us_names.contains(&r.bots[x])).expect("our bot not in this game");
    let mut s = e.new_match(r.seed);
    let mut next = 0usize;
    for tt in &r.ticks {
        if s.tick >= tick {
            break;
        }
        e.step(&mut s, &tt.turns);
        next += 1;
    }
    let find = |f: fn(&AttackKind) -> bool| e.rules.attacks.iter().position(|a| f(&a.kind)).unwrap_or(0) as u8;
    let (gun, frost, rep) = (
        find(|k| matches!(k, AttackKind::Projectile { .. })),
        find(|k| matches!(k, AttackKind::Area { .. })),
        find(|k| matches!(k, AttackKind::Burst { .. })),
    );
    let (a, b) = (&s.fighters[us], &s.fighters[1 - us]);
    println!(
        "{} tick {}: us {} at {:?} hp {} (step cd {}, gun cd {}), them {} at {:?} hp {} (step cd {}, gun cd {}); {} shots in flight",
        e.map.name, s.tick, r.bots[us], a.pos, a.hp, a.cd_move, a.cd_attack[gun as usize], r.bots[1 - us], b.pos, b.hp, b.cd_move, b.cd_attack[gun as usize], s.n_projectiles
    );
    let mut sv = Solver { e, us, gun, frost, rep, memo: HashMap::new(), low, steps: 0, lps: 0, opts_sum: [0; 2] };
    println!("hp is part of a situation only at or under {low} hp (--low; 99999 = always, the old way)");
    let mut last = 0.0f64;
    for d in 1..=maxd {
        let t0 = Instant::now();
        let (m0, s0, l0, o0) = (sv.memo.len(), sv.steps, sv.lps, sv.opts_sum);
        let v = sv.value(&s, d);
        let dt = t0.elapsed().as_secs_f64();
        let new = sv.memo.len() - m0;
        let nodes = (sv.lps - l0).max(1);
        println!(
            "depth {d}: worth {v:+.2} hp | {new} new situations solved ({} stored), {:.1}M engine ticks, options a situation us {:.1} them {:.1} | {dt:.1} s",
            sv.memo.len(), (sv.steps - s0) as f64 / 1e6, (sv.opts_sum[0] - o0[0]) as f64 / nodes as f64, (sv.opts_sum[1] - o0[1]) as f64 / nodes as f64
        );
        // our best odds at the root
        let ao = sv.options(&s, us);
        let bo = sv.options(&s, 1 - us);
        let mut m = vec![vec![0f32; bo.len()]; ao.len()];
        for (i, ta) in ao.iter().enumerate() {
            for (j, tb) in bo.iter().enumerate() {
                let mut t = [RawTurn::IDLE; 2];
                t[us] = *ta;
                t[1 - us] = *tb;
                let mut x = s;
                e.step(&mut x, &t);
                m[i][j] = sv.value(&x, d - 1);
            }
        }
        let (_, x) = solve(&m);
        let mut mix: Vec<(f64, String)> = x.iter().zip(&ao).filter(|(p, _)| **p > 0.005).map(|(p, t)| (*p, describe(t))).collect();
        mix.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        println!("   our best odds: {}", mix.iter().map(|(p, t)| format!("{t} {:.0}%", p * 100.0)).collect::<Vec<_>>().join(", "));
        if let Some(t) = r.ticks.get(next) {
            println!("   we really sent: {}; they sent: {}", describe(&t.turns[us]), describe(&t.turns[1 - us]));
            // the real move's worth: guaranteed (their best reply) and against their real reply
            let mut x = s;
            let mut tt = [RawTurn::IDLE; 2];
            tt[us] = t.turns[us];
            let row: Vec<f32> = bo.iter().map(|tb| { let mut y = s; let mut p = [RawTurn::IDLE; 2]; p[us] = t.turns[us]; p[1 - us] = *tb; e.step(&mut y, &p); sv.value(&y, d - 1) }).collect();
            tt[1 - us] = t.turns[1 - us];
            e.step(&mut x, &tt);
            let real = sv.value(&x, d - 1);
            let guar = row.iter().cloned().fold(f32::INFINITY, f32::min);
            let best_reply = bo[row.iter().position(|v| *v == guar).unwrap()];
            println!("   our real move: guaranteed worth {guar:+.2} (their best reply: {}), worth against their real reply {real:+.2}; best guaranteed {v:+.2}", describe(&best_reply));
        }
        let growth = if last > 0.05 { dt / last } else { 30.0 };
        if dt * growth > stop_s {
            println!("stop: depth {} would take about {:.0} s (x{:.1} growth)", d + 1, dt * growth, growth);
            break;
        }
        last = dt;
    }
}
