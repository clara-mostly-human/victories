//! aimworth NET LIST: how sure a shot can be, by which aims are allowed. In positions of real games with the other in sight and the gun ready: the
//! chance that the other cannot get away, when it moves this turn as the network expects of it (it does not know of the shot yet) and from the next
//! turn on in the best way (it sees it), over three ticks, the shooter standing. A line each: tiles apart, could the other step, the chance with the
//! aim at its tile, the best with aims at the tiles its moves lead to (what our search has), the best over every way to fly.
use std::collections::{HashMap, HashSet};
use victris_engine::geom::{shot_tiles, Ray, ShotBuf};
use victris_engine::observe::can_see;
use victris_engine::pvnet::{class_of, turns_full, PvNet};
use victris_engine::replay::parse_replay;
use victris_engine::turn::{AttackIn, TargetIn};
use victris_engine::state::FState;
use victris_engine::{Engine, RawTurn, State};
type P = [i32; 2];
type B = [u64; 10];
fn bit(b: &mut B, p: P) { let i = (p[1] * 25 + p[0]) as usize; b[i / 64] |= 1 << (i % 64); }
fn has(b: &B, p: P) -> bool { let i = (p[1] * 25 + p[0]) as usize; b[i / 64] >> (i % 64) & 1 == 1 }
fn inside(a: &B, b: &B) -> bool { a.iter().zip(b).all(|(x, y)| x & !y == 0) }

fn moves(e: &Engine, s: &State, o: usize) -> Vec<(RawTurn, State, P)> {
    if s.result.is_some() { return vec![(RawTurn::IDLE, *s, s.fighters[o].pos)]; }
    let mut l = Vec::new();
    turns_full(e, s, o, &[], 0, &mut l);
    let mut out: Vec<(RawTurn, State, P)> = Vec::new();
    for t in l.iter().filter(|t| matches!(t.attack, AttackIn::None)) {
        let mut pair = [RawTurn::IDLE; 2];
        pair[o] = *t;
        let mut q = *s;
        e.step(&mut q, &pair);
        out.push((*t, q, q.fighters[o].pos));
    }
    out
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let net = PvNet::load(std::path::Path::new(&a[0])).unwrap();
    // every way to fly: the directions with no common divisor, up to 24 tiles
    let gcd = |mut a: i32, mut b: i32| { while b != 0 { (a, b) = (b, a % b); } a.abs() };
    let reach: i32 = std::env::var("REACH").ok().and_then(|v| v.parse().ok()).unwrap_or(20);
    let every: Vec<P> = (-reach..=reach).flat_map(|x| (-reach..=reach).map(move |y| [x, y])).filter(|d| gcd(d[0], d[1]) == 1).collect();
    let mut buf = ShotBuf::new();
    let inmap = std::env::var("INMAP").is_ok();
    for f in std::fs::read_to_string(&a[1]).unwrap().lines() {
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        if !text.lines().next().is_some_and(|h| h.contains(&format!("\"map\":\"{}\"", net.map))) { continue; }
        let Ok(r) = parse_replay(&text) else { continue };
        let e = &r.engine;
        let gun = e.rules.attacks.iter().position(|a| a.name == "ranged").unwrap();
        let mut s = e.new_match(r.seed);
        for t in &r.ticks {
            if s.result.is_some() { break; }
            for x in 0..2 {
                let (p, q) = (s.fighters[x].pos, s.fighters[1 - x].pos);
                let far = (p[0] - q[0]).abs().max((p[1] - q[1]).abs());
                let shot = match t.turns[x].attack { AttackIn::Named { attack, target: TargetIn::Tile(w) } if attack as usize == gun => Some(w), _ => None };
                if s.fighters[x].cd_attack[gun] != 0 || !can_see(&e.rules, &e.map, p, q) || s.fighters[1 - x].state != FState::Idle && false { continue; }
                if shot.is_none() && (s.tick + x as i32 * 3) % 7 != 0 { continue; }
                let o = 1 - x;
                // it fires from where its own move takes it
                let p = if shot.is_some() { let mut pair = [RawTurn::IDLE; 2]; pair[x] = RawTurn { attack: AttackIn::None, ..t.turns[x] }; let mut w = s; e.step(&mut w, &pair); w.fighters[x].pos } else { p };
                let ev = net.eval(e, &s);
                let mut l = Vec::new();
                turns_full(e, &s, o, &[], 0, &mut l);
                let top = l.iter().map(|t| ev.logits[o][class_of(t)]).fold(f32::MIN, f32::max);
                let mut share: HashMap<P, f32> = HashMap::new();
                let first = moves(e, &s, o);
                let mut sum = 0.0;
                for t in &l {
                    let w = (ev.logits[o][class_of(t)] - top).exp();
                    let Some(m) = first.iter().find(|m| m.0.mv == t.mv && m.0.dash == t.dash) else { continue };
                    *share.entry(m.2).or_default() += w;
                    sum += w;
                }
                let paths: Vec<(P, f32, Vec<(P, B)>)> = share.iter().map(|(at, w)| {
                    let m = first.iter().find(|m| m.2 == *at).unwrap();
                    (*at, w / sum, moves(e, &m.1, o).into_iter().map(|n| { let mut b = B::default(); moves(e, &n.1, o).iter().for_each(|k| bit(&mut b, k.2)); (n.2, b) }).collect())
                }).collect();
                let mut sweep = |d: P| -> [B; 3] {
                    let ray = Ray::new(p, [p[0] + d[0], p[1] + d[1]]);
                    let mut swept: [B; 3] = Default::default();
                    'fly: for (k, tiles) in swept.iter_mut().enumerate() {
                        shot_tiles(&ray, k as i64 * 2000, (k as i64 + 1) * 2000, &mut buf);
                        for rt in buf.as_slice() { if e.map.is_wall(rt.tile) { break 'fly; } bit(tiles, rt.tile); }
                    }
                    swept
                };
                let worth = |w: &[B; 3]| -> f32 { paths.iter().filter(|(at, _, next)| has(&w[0], *at) || next.iter().all(|(b, then)| has(&w[1], *b) || inside(then, &w[2]))).map(|v| v.1).sum::<f32>() + 0.0 };
                let mut seen: HashSet<[B; 3]> = HashSet::new();
                let to = |c: P| [c[0] - p[0], c[1] - p[1]];
                let here = if q == p { 0.0 } else { worth(&sweep(to(q))) };
                let ours = share.keys().filter(|c| **c != p).map(|c| worth(&sweep(to(*c)))).fold(here, f32::max);
                let mut all = ours;
                for d in every.iter().filter(|d| !inmap || { let c = [p[0] + d[0], p[1] + d[1]]; c[0] >= 0 && c[1] >= 0 && c[0] < e.map.w && c[1] < e.map.h }) { let w = sweep(*d); if seen.insert(w) { all = all.max(worth(&w)); } }
                let did = shot.filter(|w| *w != p).map_or(-1.0, |w| worth(&sweep(to(w))));
                println!("{far} {} {here:.3} {ours:.3} {all:.3} {did:.3} {}", (first.len() > 1) as u8, r.bots[x].replace(' ', "_"));
            }
            e.step(&mut s, &t.turns);
        }
    }
}
