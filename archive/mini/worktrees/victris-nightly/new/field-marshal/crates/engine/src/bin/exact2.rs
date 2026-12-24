//! exact2: every combination, cheaper (the owner Dec 20 19:15Z). Same game and worth as exact.rs, but:
//!   1. threads: the situations under the root are shared out, one store of solved situations
//!   2. moves grouped by what they do: options a cooldown or a wall makes impossible are never
//!      tried, and two options are one when they lead to the same situations against every reply
//!      (found from the payoff table itself, no probes)
//!   exact2 --replay FILE --tick T [--us NAMES] [--max 15] [--stop-s 3600] [--threads 6]
use std::collections::HashMap;
use std::io::Read;
use std::sync::Mutex;
use std::time::Instant;
use victris_engine::replay::parse_replay;
use victris_engine::rules::AttackKind;
use victris_engine::state::{FState, State};
use victris_engine::{Engine, RawTurn};

fn arg(a: &[String], n: &str) -> Option<String> {
    a.iter().position(|x| x == n).and_then(|i| a.get(i + 1)).cloned()
}

type K = (u64, u64);

fn key(s: &State) -> K {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut put = |v: i64| {
        h1 = (h1 ^ v as u64).wrapping_mul(0x0000_0100_0000_01b3);
        h2 = (h2.rotate_left(5) ^ v as u64).wrapping_mul(0x51_7cc1_b727_220a_95);
    };
    put(s.tick as i64);
    for f in &s.fighters {
        for v in [f.pos[0], f.pos[1], f.hp, f.state as i32, f.state_end - s.tick, f.cd_move, f.cd_dash, f.cd_shout, f.ticks_outside, f.invulnerable as i32, f.alive as i32, f.power_until] {
            put(v as i64);
        }
        for c in f.cd_attack {
            put(c as i64);
        }
    }
    put(-1);
    for p in s.projectiles() {
        for v in [p.owner as i32, p.attack as i32, p.origin[0], p.origin[1], p.target[0], p.target[1], p.traveled, p.max_travel, p.pos[0], p.pos[1], p.exact_pos[0], p.exact_pos[1], p.speed, p.damage, p.bounces_left] {
            put(v as i64);
        }
    }
    put(-2);
    for a in s.areas() {
        for v in [a.owner as i32, a.attack as i32, a.pos[0], a.pos[1], a.origin[0], a.origin[1], a.launched_tick, a.explodes_tick, a.radius, a.damage, a.slow] {
            put(v as i64);
        }
    }
    put(-3);
    for p in &s.pads {
        put(p.available as i64);
        put(p.respawn_tick as i64);
    }
    put(s.zone_radius as i64);
    put(s.result.map(|r| r.final_tick as i64 * 4 + r.winner.map(|w| w as i64).unwrap_or(3)).unwrap_or(-9));
    (h1, h2)
}

struct Shared<'a> {
    e: &'a Engine,
    us: usize,
    idx: [u8; 3],
    memo: Vec<Mutex<HashMap<(K, u8), f32>>>,
    solved: std::sync::atomic::AtomicU64,
    steps: std::sync::atomic::AtomicU64,
}

impl<'a> Shared<'a> {
    fn worth(&self, s: &State) -> f32 {
        let (a, b) = (&s.fighters[self.us], &s.fighters[1 - self.us]);
        let mut v = (a.hp - b.hp) as f32;
        if !b.alive || b.state == FState::Dead { v += 200.0 }
        if !a.alive || a.state == FState::Dead { v -= 200.0 }
        v
    }

    fn options(&self, s: &State, side: usize) -> Vec<RawTurn> {
        let f = &s.fighters[side];
        if f.state != FState::Idle || !f.alive {
            return vec![RawTurn::IDLE];
        }
        let o = s.fighters[1 - side].pos;
        let mut moves = vec![RawTurn::IDLE];
        if f.cd_move == 0 {
            for d in 0..8u8 {
                if !self.e.map.step_blocked(f.pos, d) {
                    moves.push(RawTurn::step(d));
                }
            }
        }
        let [gun, frost, rep] = self.idx;
        let mut out = Vec::new();
        for m in moves {
            out.push(m);
            if f.cd_attack[gun as usize] == 0 {
                out.push(m.with_attack(gun, o));
                for d in [[-1, -1], [0, -1], [1, -1], [-1, 0], [1, 0], [-1, 1], [0, 1], [1, 1]] {
                    out.push(m.with_attack(gun, [o[0] + d[0], o[1] + d[1]]));
                }
            }
            if f.cd_attack[frost as usize] == 0 {
                out.push(m.with_attack(frost, o));
            }
            if f.cd_attack[rep as usize] == 0 {
                out.push(m.with_burst(rep));
            }
        }
        if f.cd_dash == 0 {
            for d in 0..8u8 {
                out.push(RawTurn::dash(d));
            }
        }
        out
    }

    /// the payoff table's children, with options that do the same thing merged
    fn table(&self, s: &State) -> (Vec<RawTurn>, Vec<RawTurn>, Vec<Vec<State>>) {
        let a = self.options(s, self.us);
        let b = self.options(s, 1 - self.us);
        let mut kids = vec![Vec::with_capacity(b.len()); a.len()];
        let mut keys = vec![Vec::with_capacity(b.len()); a.len()];
        for (i, ta) in a.iter().enumerate() {
            for tb in &b {
                let mut t = [RawTurn::IDLE; 2];
                t[self.us] = *ta;
                t[1 - self.us] = *tb;
                let mut x = *s;
                self.e.step(&mut x, &t);
                keys[i].push(key(&x));
                kids[i].push(x);
            }
        }
        self.steps.fetch_add((a.len() * b.len()) as u64, std::sync::atomic::Ordering::Relaxed);
        // merge rows that are the same against every reply, then columns
        let mut rows: Vec<usize> = Vec::new();
        for i in 0..a.len() {
            if !rows.iter().any(|&r| keys[r] == keys[i]) {
                rows.push(i);
            }
        }
        let mut cols: Vec<usize> = Vec::new();
        for j in 0..b.len() {
            if !cols.iter().any(|&c| rows.iter().all(|&r| keys[r][c] == keys[r][j])) {
                cols.push(j);
            }
        }
        let ka: Vec<RawTurn> = rows.iter().map(|&r| a[r]).collect();
        let kb: Vec<RawTurn> = cols.iter().map(|&c| b[c]).collect();
        let m: Vec<Vec<State>> = rows.iter().map(|&r| cols.iter().map(|&c| kids[r][c]).collect()).collect();
        (ka, kb, m)
    }

    fn value(&self, s: &State, d: u8) -> f32 {
        if d == 0 || s.result.is_some() {
            return self.worth(s);
        }
        let k = key(s);
        let shard = (k.0 as usize) % self.memo.len();
        if let Some(v) = self.memo[shard].lock().unwrap().get(&(k, d)) {
            return *v;
        }
        let (_, _, kids) = self.table(s);
        let m: Vec<Vec<f32>> = kids.iter().map(|row| row.iter().map(|x| self.value(x, d - 1)).collect()).collect();
        let v = solve(&m).0;
        self.memo[shard].lock().unwrap().insert((k, d), v);
        self.solved.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        v
    }

    /// the most damage `victim` can take in the next `t` ticks (a safe cap: every attack the other
    /// can fire lands, at the power multiplier, every shot and frost in flight lands; capped by hp)
    fn cap(&self, s: &State, victim: usize, t: i32) -> (i32, bool) {
        if t <= 0 { return (0, false) }
        let r = &self.e.rules;
        let att = &s.fighters[1 - victim];
        let mul = r.pickups.as_ref().and_then(|p| p.power.as_ref()).map(|p| (p.mul_num + p.mul_den - 1) / p.mul_den).unwrap_or(1).max(1);
        let mut dmg = 0;
        for (k, &i) in self.idx.iter().enumerate() {
            let a = &r.attacks[i as usize];
            let cd = att.cd_attack[i as usize];
            if att.alive && cd <= t - 1 {
                let n = 1 + (t - 1 - cd) / a.cooldown.max(1);
                dmg += n * (a.damage * mul + if k == 2 { r.wall_slam_damage } else { 0 });
            }
        }
        for p in s.projectiles() { dmg += p.damage * mul; }
        for a in s.areas() { dmg += a.damage * mul; }
        if s.tick + t >= 190 { dmg += 30 * t; }
        let hp = s.fighters[victim].hp;
        (dmg.min(hp.max(0)), dmg >= hp)
    }

    fn bounds(&self, s: &State, d: u8) -> (f32, f32) {
        let w = self.worth(s);
        if d == 0 || s.result.is_some() { return (w, w) }
        let (du, die_u) = self.cap(s, self.us, d as i32);
        let (dt, die_t) = self.cap(s, 1 - self.us, d as i32);
        (w - du as f32 - if die_u { 200.0 } else { 0.0 }, w + dt as f32 + if die_t { 200.0 } else { 0.0 })
    }

    /// the same value as `value`, found by adding moves only when they do better (each side's
    /// best reply to the other's current odds), with moves skipped whose best case cannot do better
    fn value_do(&self, s: &State, d: u8) -> f32 {
        if d == 0 || s.result.is_some() {
            return self.worth(s);
        }
        let k = key(s);
        let shard = (k.0 as usize) % self.memo.len();
        if let Some(v) = self.memo[shard].lock().unwrap().get(&(k, d)) {
            return *v;
        }
        let (a, b, kids) = self.table(s);
        let v = self.oracle(&kids, d, a.len(), b.len()).0;
        self.memo[shard].lock().unwrap().insert((k, d), v);
        self.solved.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        v
    }

    /// returns the value, the rows and columns brought in, and our odds over all rows
    fn oracle(&self, kids: &[Vec<State>], d: u8, na: usize, nb: usize) -> (f32, usize, usize, Vec<f64>) {
        let mut val: Vec<Vec<Option<f32>>> = vec![vec![None; nb]; na];
        let mut bnd: Vec<Vec<Option<(f32, f32)>>> = vec![vec![None; nb]; na];
        let mut ar = vec![0usize];
        let mut bc = vec![0usize];
        let eps = 1e-4f32;
        loop {
            for &i in &ar { for &j in &bc { if val[i][j].is_none() { val[i][j] = Some(self.value_do(&kids[i][j], d - 1)); } } }
            let m: Vec<Vec<f32>> = ar.iter().map(|&i| bc.iter().map(|&j| val[i][j].unwrap()).collect()).collect();
            let (v, x) = solve(&m);
            let mt: Vec<Vec<f32>> = (0..bc.len()).map(|j| (0..ar.len()).map(|i| -m[i][j]).collect()).collect();
            let (_, y) = solve(&mt);
            // our best reply to their odds y
            let ys: Vec<(usize, f64)> = bc.iter().zip(&y).filter(|(_, p)| **p > 1e-9).map(|(&j, &p)| (j, p)).collect();
            let xs: Vec<(usize, f64)> = ar.iter().zip(&x).filter(|(_, p)| **p > 1e-9).map(|(&i, &p)| (i, p)).collect();
            let mut cands: Vec<(f32, usize)> = (0..na).filter(|i| !ar.contains(i)).map(|i| {
                let ub: f64 = ys.iter().map(|&(j, p)| { let bb = *bnd[i][j].get_or_insert_with(|| self.bounds(&kids[i][j], d - 1)); p * bb.1 as f64 }).sum();
                (ub as f32, i)
            }).collect();
            cands.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
            let mut best = v + eps;
            let mut add_a = None;
            for (ub, i) in cands {
                if ub <= best { break }
                let e: f64 = ys.iter().map(|&(j, p)| { let x = *val[i][j].get_or_insert_with(|| self.value_do(&kids[i][j], d - 1)); p * x as f64 }).sum();
                if e as f32 > best { best = e as f32; add_a = Some(i); }
            }
            // their best reply to our odds x
            let mut cands: Vec<(f32, usize)> = (0..nb).filter(|j| !bc.contains(j)).map(|j| {
                let lb: f64 = xs.iter().map(|&(i, p)| { let bb = *bnd[i][j].get_or_insert_with(|| self.bounds(&kids[i][j], d - 1)); p * bb.0 as f64 }).sum();
                (lb as f32, j)
            }).collect();
            cands.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            let mut worst = v - eps;
            let mut add_b = None;
            for (lb, j) in cands {
                if lb >= worst { break }
                let e: f64 = xs.iter().map(|&(i, p)| { let x = *val[i][j].get_or_insert_with(|| self.value_do(&kids[i][j], d - 1)); p * x as f64 }).sum();
                if (e as f32) < worst { worst = e as f32; add_b = Some(j); }
            }
            if add_a.is_none() && add_b.is_none() {
                let mut full = vec![0.0; na];
                for (k, &i) in ar.iter().enumerate() { full[i] = x[k]; }
                return (v, ar.len(), bc.len(), full);
            }
            if let Some(i) = add_a { ar.push(i) }
            if let Some(j) = add_b { bc.push(j) }
        }
    }

    /// the root, with the situations under it shared among threads
    fn root(&self, s: &State, d: u8, threads: usize) -> (f32, Vec<RawTurn>, Vec<RawTurn>, Vec<Vec<f32>>) {
        let (a, b, kids) = self.table(s);
        let flat: Vec<(usize, usize)> = (0..a.len()).flat_map(|i| (0..b.len()).map(move |j| (i, j))).collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let out: Mutex<Vec<Vec<f32>>> = Mutex::new(vec![vec![0.0; b.len()]; a.len()]);
        std::thread::scope(|sc| {
            for _ in 0..threads {
                sc.spawn(|| loop {
                    let n = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(&(i, j)) = flat.get(n) else { break };
                    let v = self.value(&kids[i][j], d - 1);
                    out.lock().unwrap()[i][j] = v;
                });
            }
        });
        let m = out.into_inner().unwrap();
        (solve(&m).0, a, b, m)
    }
}

/// The value of the matrix game (row player maximizes) and the row player's best odds.
fn solve(m: &[Vec<f32>]) -> (f32, Vec<f64>) {
    let n = m.len();
    let k = m[0].len();
    let maximin = m.iter().map(|r| r.iter().cloned().fold(f32::INFINITY, f32::min)).fold(f32::NEG_INFINITY, f32::max);
    let minimax = (0..k).map(|j| m.iter().map(|r| r[j]).fold(f32::NEG_INFINITY, f32::max)).fold(f32::INFINITY, f32::min);
    if maximin == minimax {
        let i = m.iter().position(|r| r.iter().cloned().fold(f32::INFINITY, f32::min) == maximin).unwrap();
        let mut x = vec![0.0; n];
        x[i] = 1.0;
        return (maximin, x);
    }
    let mut rows: Vec<usize> = (0..n).collect();
    let mut cols: Vec<usize> = (0..k).collect();
    loop {
        let mut changed = false;
        let mut keep = Vec::new();
        for (ii, &i) in rows.iter().enumerate() {
            let dom = rows.iter().enumerate().any(|(jj, &j)| jj != ii && cols.iter().all(|&c| m[j][c] >= m[i][c]) && (cols.iter().any(|&c| m[j][c] > m[i][c]) || jj < ii));
            if !dom { keep.push(i) } else { changed = true }
        }
        rows = keep;
        let mut keep = Vec::new();
        for (ii, &i) in cols.iter().enumerate() {
            let dom = cols.iter().enumerate().any(|(jj, &j)| jj != ii && rows.iter().all(|&r| m[r][j] <= m[r][i]) && (rows.iter().any(|&r| m[r][j] < m[r][i]) || jj < ii));
            if !dom { keep.push(i) } else { changed = true }
        }
        cols = keep;
        if !changed { break }
    }
    let (n2, k2) = (rows.len(), cols.len());
    let lo = rows.iter().flat_map(|&r| cols.iter().map(move |&c| m[r][c])).fold(f32::INFINITY, f32::min) as f64;
    let shift = 1.0 - lo;
    let w = k2 + n2 + 1;
    let mut t = vec![0f64; (n2 + 1) * w];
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
        let mut ent = None;
        let mut best = -1e-12;
        for c in 0..w - 1 {
            if t[n2 * w + c] < best { best = t[n2 * w + c]; ent = Some(c); }
        }
        let Some(e) = ent else { break };
        let mut lv = None;
        let mut ratio = f64::INFINITY;
        for r in 0..n2 {
            let a = t[r * w + e];
            if a > 1e-12 {
                let q = t[r * w + w - 1] / a;
                if q < ratio - 1e-12 { ratio = q; lv = Some(r); }
            }
        }
        let Some(l) = lv else { break };
        let p = t[l * w + e];
        for c in 0..w { t[l * w + c] /= p; }
        for r in 0..=n2 {
            if r != l {
                let f = t[r * w + e];
                if f != 0.0 { for c in 0..w { t[r * w + c] -= f * t[l * w + c]; } }
            }
        }
    }
    let sum_y = t[n2 * w + w - 1];
    let mut x = vec![0.0; n];
    for (ri, &r) in rows.iter().enumerate() {
        x[r] = t[n2 * w + k2 + ri] / sum_y;
    }
    ((1.0 / sum_y - shift) as f32, x)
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

fn rel(t: &RawTurn, opp: [i32; 2]) -> String {
    use victris_engine::turn::{AttackIn, DirIn, TargetIn};
    let dirs = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    let mut s = match (t.mv, t.dash) {
        (_, DirIn::Dir(d)) => format!("dash {}", dirs.get(d as usize).unwrap_or(&"?")),
        (DirIn::Dir(d), _) => format!("step {}", dirs.get(d as usize).unwrap_or(&"?")),
        _ => "stay".into(),
    };
    if let AttackIn::Named { attack, target } = t.attack {
        match target {
            TargetIn::Tile(p) => s += &format!(" +a{attack}@{:+},{:+}", p[0] - opp[0], p[1] - opp[1]),
            _ => s += &format!(" +a{attack}"),
        }
    }
    s
}

/// --perturb: which details change the best move (the owner Dec 20 20:23Z)
fn perturb(args: &[String]) {
    let list = arg(args, "--perturb").unwrap();
    let dir = arg(args, "--games").expect("--games");
    let d: u8 = arg(args, "--depth").map(|v| v.parse().unwrap()).unwrap_or(3);
    let names: Vec<String> = arg(args, "--us").unwrap_or_else(|| "foot-soldier,field-marshal".into()).split(',').map(str::to_string).collect();
    let mut w = std::fs::File::create(arg(args, "--csv").expect("--csv")).unwrap();
    use std::io::Write;
    writeln!(w, "g,t,variant,detail,base_move,var_move,same,base_worth,var_worth,base_secs").unwrap();
    for line in std::fs::read_to_string(&list).unwrap().lines() {
        let mut it = line.split_whitespace();
        let (Some(g), Some(t)) = (it.next(), it.next()) else { continue };
        let tick: i32 = t.parse().unwrap();
        let Ok(text) = std::fs::read_to_string(format!("{dir}/{g}.jsonl")) else { continue };
        let Ok(r) = parse_replay(&text) else { continue };
        let e = &r.engine;
        let Some(us) = (0..2).find(|&x| names.contains(&r.bots[x])) else { continue };
        let mut s = e.new_match(r.seed);
        for tt in &r.ticks { if s.tick >= tick { break } e.step(&mut s, &tt.turns); }
        if s.result.is_some() { continue }
        let find = |f: fn(&AttackKind) -> bool| e.rules.attacks.iter().position(|a| f(&a.kind)).unwrap_or(0) as u8;
        let idx = [find(|k| matches!(k, AttackKind::Projectile { .. })), find(|k| matches!(k, AttackKind::Area { .. })), find(|k| matches!(k, AttackKind::Burst { .. }))];
        let sh = Shared { e, us, idx, memo: (0..64).map(|_| Mutex::new(HashMap::new())).collect(), solved: 0.into(), steps: 0.into() };
        let best = |st: &State| -> (String, f32) {
            let (a, b, kids) = sh.table(st);
            let (v, _, _, x) = sh.oracle(&kids, d, a.len(), b.len());
            let i = (0..x.len()).max_by(|&p, &q| x[p].partial_cmp(&x[q]).unwrap()).unwrap();
            (rel(&a[i], st.fighters[1 - us].pos), v)
        };
        let t0 = Instant::now();
        let (bm, bv) = best(&s);
        let secs = t0.elapsed().as_secs_f64();
        let mut vars: Vec<(String, String, State)> = Vec::new();
        // hp: both up or down by 20, and only ours
        let mx = e.rules.max_hp;
        let dh = if s.fighters[0].hp > 60 && s.fighters[1].hp > 60 { -20 } else { 20 };
        if s.fighters.iter().all(|f| f.hp + dh <= mx && f.hp + dh > 0) {
            let mut x = s; x.fighters[0].hp += dh; x.fighters[1].hp += dh; vars.push(("hp both".into(), format!("{dh:+}"), x));
        }
        if s.fighters[us].hp + dh <= mx && s.fighters[us].hp + dh > 0 {
            let mut x = s; x.fighters[us].hp += dh; vars.push(("hp ours".into(), format!("{dh:+}"), x));
        }
        // each shot / frost in flight removed
        for k in 0..s.n_projectiles as usize {
            let p = s.projectiles[k];
            let dist = s.fighters.iter().map(|f| (f.pos[0] - p.pos[0]).abs().max((f.pos[1] - p.pos[1]).abs())).min().unwrap();
            let mut x = s;
            for j in k..x.n_projectiles as usize - 1 { x.projectiles[j] = x.projectiles[j + 1]; }
            x.n_projectiles -= 1;
            vars.push(("shot removed".into(), format!("{}'s, {} from nearest fighter, {} left", if p.owner as usize == us { "our" } else { "their" }, dist, p.max_travel - p.traveled), x));
        }
        for k in 0..s.n_areas as usize {
            let mut x = s;
            for j in k..x.n_areas as usize - 1 { x.areas[j] = x.areas[j + 1]; }
            x.n_areas -= 1;
            vars.push(("frost removed".into(), String::new(), x));
        }
        // the whole fight moved one tile
        for dd in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
            let mut x = s;
            let mv = |p: &mut [i32; 2]| { p[0] += dd[0]; p[1] += dd[1]; };
            for f in x.fighters.iter_mut() { mv(&mut f.pos); }
            for k in 0..x.n_projectiles as usize { let p = &mut x.projectiles[k]; mv(&mut p.pos); mv(&mut p.origin); mv(&mut p.target); mv(&mut p.exact_pos); }
            for k in 0..x.n_areas as usize { let a = &mut x.areas[k]; mv(&mut a.pos); mv(&mut a.origin); }
            if x.fighters.iter().all(|f| e.map.in_bounds(f.pos) && !e.map.is_wall(f.pos)) {
                vars.push(("moved 1 tile".into(), format!("{:+},{:+}", dd[0], dd[1]), x));
            }
        }
        // cooldowns that are running: 3 ticks longer
        for side in 0..2 {
            let who = if side == us { "our" } else { "their" };
            let f = s.fighters[side];
            let cds: [(&str, i32); 5] = [("step", f.cd_move), ("dash", f.cd_dash), ("gun", f.cd_attack[idx[0] as usize]), ("frost", f.cd_attack[idx[1] as usize]), ("repulsor", f.cd_attack[idx[2] as usize])];
            for (k, (name, cd)) in cds.iter().enumerate() {
                if *cd == 0 { continue }
                let mut x = s;
                let ff = &mut x.fighters[side];
                match k { 0 => ff.cd_move += 3, 1 => ff.cd_dash += 3, 2 => ff.cd_attack[idx[0] as usize] += 3, 3 => ff.cd_attack[idx[1] as usize] += 3, _ => ff.cd_attack[idx[2] as usize] += 3 }
                vars.push(("cooldown +3".into(), format!("{who} {name} {cd}"), x));
            }
        }
        // pads flipped
        for k in 0..s.pads.len() {
            let mut x = s; x.pads[k].available = !x.pads[k].available;
            vars.push(("pad flipped".into(), format!("pad {k} {}", if s.pads[k].available { "taken" } else { "back" }), x));
        }
        for (name, detail, x) in vars {
            let (vm, vv) = best(&x);
            writeln!(w, "{g},{tick},{name},{detail},{bm},{vm},{},{bv:.3},{vv:.3},{secs:.1}", (vm == bm) as u8).unwrap();
        }
        w.flush().unwrap();
        eprintln!("{g} {tick}: {bm} ({secs:.1} s)");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--perturb") { return perturb(&args); }
    let file = arg(&args, "--replay").expect("--replay");
    let tick: i32 = arg(&args, "--tick").expect("--tick").parse().unwrap();
    let names: Vec<String> = arg(&args, "--us").unwrap_or_else(|| "foot-soldier,field-marshal".into()).split(',').map(str::to_string).collect();
    let maxd: u8 = arg(&args, "--max").map(|v| v.parse().unwrap()).unwrap_or(15);
    let stop_s: f64 = arg(&args, "--stop-s").map(|v| v.parse().unwrap()).unwrap_or(3600.0);
    let threads: usize = arg(&args, "--threads").map(|v| v.parse().unwrap()).unwrap_or(6);
    let oracle = args.iter().any(|a| a == "--oracle");
    let text = if file.ends_with(".gz") {
        String::from_utf8(std::process::Command::new("gzip").arg("-dc").arg(&file).output().unwrap().stdout).unwrap()
    } else {
        let mut s = String::new();
        std::fs::File::open(&file).unwrap().read_to_string(&mut s).unwrap();
        s
    };
    let r = parse_replay(&text).expect("replay");
    let e = &r.engine;
    let us = (0..2).find(|&x| names.contains(&r.bots[x])).expect("bot not in this game");
    let mut s = e.new_match(r.seed);
    let mut next = 0usize;
    for tt in &r.ticks {
        if s.tick >= tick { break }
        e.step(&mut s, &tt.turns);
        next += 1;
    }
    let find = |f: fn(&AttackKind) -> bool| e.rules.attacks.iter().position(|a| f(&a.kind)).unwrap_or(0) as u8;
    let idx = [find(|k| matches!(k, AttackKind::Projectile { .. })), find(|k| matches!(k, AttackKind::Area { .. })), find(|k| matches!(k, AttackKind::Burst { .. }))];
    let (a, b) = (&s.fighters[us], &s.fighters[1 - us]);
    println!("{} tick {}: {} at {:?} hp {}, {} at {:?} hp {}; {} threads", e.map.name, s.tick, r.bots[us], a.pos, a.hp, r.bots[1 - us], b.pos, b.hp, threads);
    let sh = Shared { e, us, idx, memo: (0..256).map(|_| Mutex::new(HashMap::new())).collect(), solved: 0.into(), steps: 0.into() };
    let real = r.ticks.get(next).map(|t| t.turns);
    let mut last = 0.0f64;
    for d in 1..=maxd {
        let t0 = Instant::now();
        let s0 = sh.solved.load(std::sync::atomic::Ordering::Relaxed);
        let st0 = sh.steps.load(std::sync::atomic::Ordering::Relaxed);
        let (v, ao, bo, x, inn) = if oracle {
            let (a, b, kids) = sh.table(&s);
            let (v, na, nb, x) = sh.oracle(&kids, d, a.len(), b.len());
            let inn = format!(" | brought in: us {na} of {}, them {nb} of {}", a.len(), b.len());
            (v, a, b, x, inn)
        } else {
            let (v, a, b, m) = sh.root(&s, d, threads);
            let (_, x) = solve(&m);
            (v, a, b, x, String::new())
        };
        let dt = t0.elapsed().as_secs_f64();
        let mut mix: Vec<(f64, String)> = x.iter().zip(&ao).filter(|(p, _)| **p > 0.005).map(|(p, t)| (*p, describe(t))).collect();
        mix.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
        println!(
            "depth {d}: worth {v:+.3} | {} new situations, {:.1}M engine ticks, root options us {}->{} them {}->{} (before->after grouping) | {dt:.1} s | best: {}",
            sh.solved.load(std::sync::atomic::Ordering::Relaxed) - s0,
            (sh.steps.load(std::sync::atomic::Ordering::Relaxed) - st0) as f64 / 1e6,
            sh.options(&s, us).len(), ao.len(), sh.options(&s, 1 - us).len(), bo.len(),
            mix.iter().map(|(p, t)| format!("{t} {:.1}%", p * 100.0)).collect::<Vec<_>>().join(", ")
        );
        if !inn.is_empty() { println!("  {inn}"); }
        if let Some(t) = real {
            // the real move's guaranteed worth: find the root row that does what it did
            let mut x0 = s;
            let mut tt = [RawTurn::IDLE; 2];
            tt[us] = t[us];
            tt[1 - us] = RawTurn::IDLE;
            let _ = &mut x0;
            let row: Vec<f32> = bo.iter().map(|tb| { let mut y = s; let mut p = [RawTurn::IDLE; 2]; p[us] = t[us]; p[1 - us] = *tb; e.step(&mut y, &p); if oracle { sh.value_do(&y, d - 1) } else { sh.value(&y, d - 1) } }).collect();
            let guar = row.iter().cloned().fold(f32::INFINITY, f32::min);
            println!("   we really sent {} (guaranteed {guar:+.2}); they sent {}", describe(&t[us]), describe(&t[1 - us]));
        }
        let growth = if last > 0.05 { dt / last } else { 30.0 };
        if dt * growth > stop_s {
            println!("stop: depth {} would take about {:.0} s (x{:.1})", d + 1, dt * growth, growth);
            break;
        }
        last = dt;
    }
}
