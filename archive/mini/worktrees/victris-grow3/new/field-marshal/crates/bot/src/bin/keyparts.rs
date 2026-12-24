//! How many positions merge when one part of the store's fingerprint is dropped or coarsened.
//! keyparts LIST.txt DEPTH THREADS : LIST holds .jsonl.gz replays (0.24.0 only are read).
//! A copy of store::print (version 5) with switches; variant "base" must give the same count
//! as store::pattern, which is checked and printed as "store".
use marshal::store::{self, reach, Sym, HIT, SYMS, VERSION};
use victris_engine::geom::{P, SUB};
use victris_engine::map::PadKind;
use victris_engine::replay::parse_replay;
use victris_engine::rules::AttackKind;
use victris_engine::state::NO_BUFF;
use victris_engine::step::zone_radius_at;
use victris_engine::{Engine, State};

#[derive(Clone, Copy, Default)]
struct F { no_end: bool, no_hp: bool, no_status: bool, cd_ready: bool, grid: Option<i32>, no_zone: bool, no_pads: bool, shots_coarse: bool, no_shots: bool, areas_coarse: bool, no_areas: bool }

struct Hsh(u64, u64);
impl Hsh {
    fn add(&mut self, x: i64) {
        let x = x as u64;
        self.0 = (self.0 ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29);
        self.1 = (self.1.rotate_left(31) ^ x.wrapping_mul(0xC2B2_AE3D_27D4_EB4F)).wrapping_mul(0x1656_67B1_9E37_79F9);
    }
}
fn cheb(a: P, b: P) -> i32 { (a[0] - b[0]).abs().max((a[1] - b[1]).abs()) }
fn sub(a: P, b: P) -> P { [a[0] - b[0], a[1] - b[1]] }

fn print(e: &Engine, s: &State, x: usize, d: u32, t: Sym, f: &F) -> u64 {
    let mut h = Hsh(0x452821E638D01377, 0xBE5466CF34E90C6C);
    let di = d as i32;
    let o = s.fighters[x].pos;
    let c = e.map.center;
    h.add(VERSION as i64);
    h.add(d as i64);
    if !f.no_end { h.add((e.rules.max_ticks - s.tick).clamp(0, di + 1) as i64); }
    let later = zone_radius_at(&e.rules, &e.map, s.tick + di);
    let mut edge = false;
    let far_as = [reach(e, s, 0, di), reach(e, s, 1, di)];
    let guns = s.n_projectiles > 0
        || (0..2).any(|i| s.fighters[i].alive && e.rules.attacks.iter().enumerate().any(|(k, a)| matches!(a.kind, AttackKind::Projectile { .. }) && s.fighters[i].cd_attack[k] < di));
    for i in [x, 1 - x] {
        let fi = &s.fighters[i];
        let rel = t.v(sub(fi.pos, o));
        let until = |v: i32| (v - s.tick).clamp(-1, di + 1);
        let power = if fi.power_until == NO_BUFF { -2 } else { until(fi.power_until) };
        let hits = (fi.hp.max(0) + HIT - 1) / HIT;
        h.add(rel[0] as i64); h.add(rel[1] as i64);
        if !f.no_hp { h.add(hits as i64); }
        h.add(fi.state as i64); h.add(fi.alive as i64);
        if !f.no_status { for v in [until(fi.state_end), fi.ticks_outside, fi.invulnerable as i32, power] { h.add(v as i64); } }
        let cd = |v: i32| if f.cd_ready { (v < di) as i64 } else { v.clamp(0, di) as i64 };
        h.add(cd(fi.cd_move)); h.add(cd(fi.cd_dash)); h.add(cd(fi.cd_shout));
        for v in fi.cd_attack.iter() { h.add(cd(*v)); }
        let mut around = (far_as[i] + if guns { di } else { 0 }).min(e.map.w.max(e.map.h));
        if let Some(g) = f.grid { around = around.min(g); }
        h.add(around as i64);
        for dy in -around..=around {
            for dx in -around..=around {
                let q = t.v([dx, dy]);
                let p = [fi.pos[0] + q[0], fi.pos[1] + q[1]];
                let far = cheb(p, c);
                let code = if e.map.is_wall(p) { 1 } else if far > s.zone_radius { edge = true; if f.no_zone { 0 } else { 2 } } else if far > later { edge = true; if f.no_zone { 0 } else { 3 } } else { 0 };
                h.add(code);
            }
        }
    }
    if !f.no_zone {
        let moves_in = if edge { (0..=di).find(|k| zone_radius_at(&e.rules, &e.map, s.tick + k) != s.zone_radius).unwrap_or(di + 1) } else { -1 };
        h.add(moves_in as i64);
    }
    if !f.no_pads {
        let mut pads: Vec<[i32; 5]> = Vec::new();
        for (i, p) in e.map.pads.iter().enumerate() {
            let st = s.pads[i];
            if (0..2).all(|k| cheb(p.pos, s.fighters[k].pos) > far_as[k]) || (!st.available && st.respawn_tick - s.tick > di) { continue; }
            let rel = t.v(sub(p.pos, o));
            let wait = if st.available { 0 } else { (st.respawn_tick - s.tick).clamp(-1, di + 2) };
            pads.push([rel[0], rel[1], matches!(p.kind, PadKind::Power) as i32, st.available as i32, wait]);
        }
        pads.sort_unstable();
        h.add(pads.len() as i64);
        for p in &pads { for v in p { h.add(*v as i64); } }
    }
    if !f.no_shots {
        let mut shots: Vec<Vec<i32>> = Vec::new();
        let mut walls_by_shot: Vec<(P, Vec<i64>)> = Vec::new();
        for p in s.projectiles() {
            let v = 1 - p.owner as usize;
            if cheb(p.pos, s.fighters[v].pos) > p.speed.max(1) * di + far_as[v] + 1 { continue; }
            let (a, b) = (t.v(sub(p.origin, o)), t.v(sub(p.target, o)));
            if f.shots_coarse {
                let at = t.v(sub(p.pos, o));
                shots.push(vec![(p.owner as usize == x) as i32, at[0], at[1], (b[0] - a[0]).signum(), (b[1] - a[1]).signum(), p.bounces_left]);
                continue;
            }
            let mut near_walls = Vec::new();
            for dy in -di..=di { for dx in -di..=di { let q = t.v([dx, dy]); near_walls.push(e.map.is_wall([p.pos[0] + q[0], p.pos[1] + q[1]]) as i64); } }
            walls_by_shot.push((t.v(sub(p.pos, o)), near_walls));
            let k = SUB as i32;
            let ex = t.v([p.exact_pos[0] - o[0] * k, p.exact_pos[1] - o[1] * k]);
            shots.push(vec![(p.owner as usize == x) as i32, p.attack as i32, a[0], a[1], b[0], b[1], ex[0], ex[1], p.traveled, p.max_travel, p.speed, p.damage, p.bounces_left]);
        }
        shots.sort_unstable();
        h.add(shots.len() as i64);
        for p in &shots { for v in p { h.add(*v as i64); } }
        walls_by_shot.sort_unstable();
        for (at, walls) in &walls_by_shot { h.add(at[0] as i64); h.add(at[1] as i64); for w in walls { h.add(*w); } }
    }
    if !f.no_areas {
        let mut areas: Vec<Vec<i32>> = Vec::new();
        for a in s.areas() {
            if (0..2).all(|k| cheb(a.pos, s.fighters[k].pos) > a.radius + far_as[k]) { continue; }
            let rel = t.v(sub(a.pos, o));
            let left = (a.explodes_tick - s.tick).clamp(-1, di + 1);
            if f.areas_coarse { areas.push(vec![(a.owner as usize == x) as i32, rel[0], rel[1], left]); }
            else { areas.push(vec![(a.owner as usize == x) as i32, a.attack as i32, rel[0], rel[1], left, a.radius, a.damage, a.slow]); }
        }
        areas.sort_unstable();
        h.add(areas.len() as i64);
        for a in &areas { for v in a { h.add(*v as i64); } }
    }
    h.0 ^ h.1
}

fn key(e: &Engine, s: &State, x: usize, d: u32, f: &F) -> u64 {
    SYMS.iter().map(|t| print(e, s, x, d, *t, f)).min().unwrap()
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let list: Vec<String> = std::fs::read_to_string(&a[1]).expect("list").lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
    let depth: u32 = a[2].parse().expect("depth");
    let threads: usize = a[3].parse().expect("threads");
    let b = F::default();
    let mut v: Vec<(&str, F)> = vec![
        ("base", b),
        ("drop game-end tick", F { no_end: true, ..b }),
        ("drop hits left (hp)", F { no_hp: true, ..b }),
        ("drop state timers, outside-zone count, power timer", F { no_status: true, ..b }),
        ("cooldowns only ready / not ready within the ticks", F { cd_ready: true, ..b }),
        ("tiles around each fighter: 2 at most", F { grid: Some(2), ..b }),
        ("tiles around each fighter: 1 at most", F { grid: Some(1), ..b }),
        ("tiles around each fighter: none", F { grid: Some(0), ..b }),
        ("drop zone edge", F { no_zone: true, ..b }),
        ("drop pads", F { no_pads: true, ..b }),
        ("shots: only side, tile, direction, bounces", F { shots_coarse: true, ..b }),
        ("drop shots", F { no_shots: true, ..b }),
        ("frost: only side, tile, fuse", F { areas_coarse: true, ..b }),
        ("drop frost", F { no_areas: true, ..b }),
    ];
    let combo = F { no_end: true, no_hp: true, no_status: true, cd_ready: true, grid: Some(2), shots_coarse: true, areas_coarse: true, ..b };
    v.push(("together: game end, hp, timers dropped; cooldowns ready/not; tiles 2; shots and frost coarse", combo));
    v.push(("same, tiles 1", F { grid: Some(1), ..combo }));
    v.push(("same, tiles 1, no pads", F { grid: Some(1), no_pads: true, ..combo }));
    let min = F { no_end: true, no_hp: true, no_status: true, cd_ready: true, grid: Some(0), no_zone: true, no_pads: true, no_shots: true, no_areas: true, ..b };
    v.push(("floor: only the other's tile, states, cooldowns ready/not", min));
    v.push(("floor + tiles 1", F { grid: Some(1), ..min }));
    v.push(("floor + coarse shots", F { no_shots: false, shots_coarse: true, ..min }));
    v.push(("floor + full shots", F { no_shots: false, ..min }));
    v.push(("floor + coarse frost", F { no_areas: false, areas_coarse: true, ..min }));
    v.push(("floor + pads", F { no_pads: false, ..min }));
    v.push(("floor + zone edge", F { no_zone: false, ..min }));
    v.push(("floor + hits left", F { no_hp: false, ..min }));
    v.push(("floor + exact cooldowns", F { cd_ready: false, ..min }));
    v.push(("floor + timers", F { no_status: false, no_end: false, ..min }));
    let nv = v.len();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let outs: Vec<(Vec<Vec<u64>>, Vec<Vec<u64>>, Vec<u64>, Vec<u64>, u64)> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads).map(|_| sc.spawn(|| {
            let (mut all, mut near) = (vec![Vec::new(); nv], vec![Vec::new(); nv]);
            let (mut sall, mut snear, mut games) = (Vec::new(), Vec::new(), 0u64);
            loop {
                let j = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(path) = list.get(j) else { break };
                let Ok(o) = std::process::Command::new("gzip").arg("-dc").arg(path).output() else { continue };
                let Ok(text) = String::from_utf8(o.stdout) else { continue };
                let Ok(r) = parse_replay(&text) else { continue };
                games += 1;
                let e = &r.engine;
                let mut s = e.new_match(r.seed);
                for t in r.ticks.iter() {
                    if s.result.is_some() { break; }
                    let close = cheb(s.fighters[0].pos, s.fighters[1].pos) <= 6;
                    for x in 0..2 {
                        let (k, _) = store::pattern(e, &s, x, depth);
                        let k = (k as u64) ^ ((k >> 64) as u64);
                        sall.push(k); if close { snear.push(k); }
                        for (n, (_, f)) in v.iter().enumerate() {
                            let k = key(e, &s, x, depth, f);
                            all[n].push(k); if close { near[n].push(k); }
                        }
                    }
                    e.step(&mut s, &t.turns);
                }
            }
            (all, near, sall, snear, games)
        })).collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let games: u64 = outs.iter().map(|o| o.4).sum();
    let count = |mut x: Vec<u64>| -> (usize, usize) { let n = x.len(); x.sort_unstable(); x.dedup(); (n, x.len()) };
    let (n, dstore) = count(outs.iter().flat_map(|o| o.2.iter().copied()).collect());
    let (nn, dstore_n) = count(outs.iter().flat_map(|o| o.3.iter().copied()).collect());
    println!("games {games}; positions {n} (within 6 tiles {nn}); depth {depth}");
    println!("{:<95} {:>10} {:>7} {:>10} {:>7}", "key", "different", "share", "close diff", "share");
    println!("{:<95} {:>10} {:>6.1}% {:>10} {:>6.1}%", "store (store::pattern, for checking)", dstore, 100.0 * dstore as f64 / n as f64, dstore_n, 100.0 * dstore_n as f64 / nn as f64);
    for (i, (name, _)) in v.iter().enumerate() {
        let (_, d1) = count(outs.iter().flat_map(|o| o.0[i].iter().copied()).collect());
        let (_, d2) = count(outs.iter().flat_map(|o| o.1[i].iter().copied()).collect());
        println!("{:<95} {:>10} {:>6.1}% {:>10} {:>6.1}%", name, d1, 100.0 * d1 as f64 / n as f64, d2, 100.0 * d2 as f64 / nn as f64);
    }
}
