//! drawn MAP LOW HIGH FILE.own...: what a turn is worth, from the drawn turns of the lesson games. In half of the stretches a quarter of a side's turns are drawn from its search's shares: there
//! chance alone decides between, say, a shot and waiting, with odds we know. One line a turn with the other in sight LOW to HIGH tiles off and the gun loaded: file, game, tick, side, tiles apart, the kind
//! of the search's first choice, the kind played, the odds of each of the 9 kinds (attack: none, gun, other x feet: stands, closer, else), hp gained on the other 8, 16 and 24 ticks on (its loss less
//! ours), the result for this side, the other's dash ready, our power-up, the other's, our value before, our own search's value 1, 2, 3, 4, 6, 8, 12, 16 and 24 ticks on.
use std::collections::HashMap;
use victris_engine::geom::DIR_VEC;
use victris_engine::observe::can_see;
use victris_engine::ownlog::{Game, SEEN};
use victris_engine::pvnet::{CLASSES, ATTACKS};
use victris_engine::{Engine, FState, State};
fn stretch(id: u64, i: usize, tick: i32) -> bool {
    const LONG: u64 = 120;
    let mix = |x: u64| { let x = (x ^ x >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9); let x = (x ^ x >> 27).wrapping_mul(0x94d0_49bb_1331_11eb); x ^ x >> 31 };
    let of = mix(id.wrapping_add(0x9e37_79b9_7f4a_7c15));
    mix(of ^ ((tick as u64 + of % LONG) / LONG * 2 + i as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15)) & 1 == 1
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = &Engine::shipped(&a[0]);
    let (low, high): (i32, i32) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let gun = e.rules.attacks.iter().position(|a| a.name == "ranged").unwrap();
    let far = |p: [i32; 2], q: [i32; 2]| (p[0] - q[0]).abs().max((p[1] - q[1]).abs());
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| for _ in 0..2 { sc.spawn(|| loop {
        let n = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let Some(f) = a[3..].get(n) else { break };
        let mut out = String::new();
        let rivals: Vec<u64> = std::fs::read_to_string(f.replace(".own", ".txt")).unwrap_or_default().lines().filter(|l| l.contains(" rival ")).filter_map(|l| l.split(' ').next()?.parse().ok()).collect();
        for (gi, g) in Game::read_all(&std::fs::read(f).unwrap()).into_iter().enumerate() {
            if rivals.contains(&g.id) { continue }
            let by: HashMap<(i32, usize), usize> = g.recs.iter().enumerate().map(|(i, r)| ((r.tick, r.me as usize), i)).collect();
            let end = g.recs.iter().map(|r| r.tick).max().unwrap_or(0);
            let whole = |t: i32| -> Option<State> { let (i, j) = (*by.get(&(t, 0))?, *by.get(&(t, 1))?); let mut s = g.recs[i].s; s.fighters[1] = g.recs[j].s.fighters[1]; Some(s) };
            for r in g.recs.iter().filter(|r| r.kind == SEEN && r.tick >= 12 && r.tick < end) {
                let (x, t) = (r.me as usize, r.tick);
                if stretch(g.id, x, t) { continue }
                let (Some(s), Some(n1)) = (whole(t), whole(t + 1)) else { continue };
                let (me, o) = (&s.fighters[x], &s.fighters[1 - x]);
                let d = far(me.pos, o.pos);
                if d < low || d > high || me.state != FState::Idle || me.cd_attack[gun] != 0 || !can_see(&e.rules, &e.map, me.pos, o.pos) { continue }
                // the class played: its feet and which weapon has a reload now
                let q = &n1.fighters[x];
                let step = [(q.pos[0] - me.pos[0]).signum(), (q.pos[1] - me.pos[1]).signum()];
                let feet = match DIR_VEC.iter().position(|w| *w == step) { None => 0, Some(d) if q.cd_dash > me.cd_dash => 9 + d, Some(d) => 1 + d };
                let att = (0..3).find(|k| q.cd_attack[*k] > me.cd_attack[*k]).map_or(0, |k| 1 + k);
                let played = feet * ATTACKS + att;
                let sum: f64 = r.pol.iter().map(|p| *p as f64).sum();
                if sum <= 0.0 || played >= CLASSES { continue }
                let best = (0..CLASSES).max_by_key(|c| (r.pol[*c], CLASSES - c)).unwrap();
                // (pushed, or a turn the list did not have)
                if r.pol[played] == 0 { continue }
                let kind = |c: usize| {
                    let (m, k) = (c / ATTACKS, c % ATTACKS);
                    let p = if m == 0 { me.pos } else { let v = DIR_VEC[(m - 1) % 8]; let l = if m > 8 { 3 } else { 1 }; [me.pos[0] + v[0] * l, me.pos[1] + v[1] * l] };
                    (if k == 0 { 0 } else if k == 1 + gun { 1 } else { 2 }) * 3 + if m == 0 { 0 } else if far(p, o.pos) < d { 1 } else { 2 }
                };
                let mut odds = [0.0; 9];
                for c in 0..CLASSES { odds[kind(c)] += 0.25 * r.pol[c] as f64 / sum + if c == best { 0.75 } else { 0.0 }; }
                let hp = |k: i32| { let w = (t + k).min(end); let mut w = w; while w > t && whole(w).is_none() { w -= 1 } whole(w).map_or(0, |z| (o.hp - z.fighters[1 - x].hp.max(0)) - (me.hp - z.fighters[x].hp.max(0))) };
                let sign = if x == 0 { 1.0 } else { -1.0 };
                // what this side's own search thinks of its position later (the result, when the game is over by then)
                let later = |k: i32| (t + k..t + k + 6).find_map(|w| if w >= end { Some(g.z as f64) } else { by.get(&(w, x)).and_then(|i| g.recs[*i].q).map(|q| q as f64) }).unwrap_or(f64::NAN) * sign;
                out += &format!("{n} {gi} {t} {x} {d} {} {} {} {} {} {} {} {} {} {} {:.3} {}\n", kind(best), kind(played), odds.map(|v| format!("{v:.4}")).join(" "), hp(8), hp(16), hp(24), g.z as f64 * sign,
                    (o.cd_dash == 0) as u8, (me.power_until > t) as u8, (o.power_until > t) as u8, r.q.unwrap_or(0.0) as f64 * sign, [1, 2, 3, 4, 6, 8, 12, 16, 24].map(|k| format!("{:.4}", later(k))).join(" "));
            }
        }
        print!("{out}");
    }); });
}
