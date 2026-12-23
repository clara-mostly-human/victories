//! ownhits FILE...: hp lost by where the shot came from, a side a game. Lesson files (.own) or replays (.jsonl, seat 0 is ours).
use std::collections::HashMap;
use victris_engine::observe::can_see;
use victris_engine::ownlog::Game;
use victris_engine::Engine;
type P = [i32; 2];
#[derive(Clone, Default)]
struct T { pos: [P; 2], hp: [i32; 2], shots: [Vec<(P, P)>; 2], dealt: [i32; 2] }
// games, ticks, hidden ticks; by victim: shots fired at it hidden, in sight; hp lost to shots fired hidden, in sight, to anything else; ticks stood still on the tile last fired from while hidden
#[derive(Default, Clone, Debug)]
struct Sum { games: f64, ticks: f64, hidden: f64, fired: [f64; 2], lost: [f64; 3], stay: f64, shots_h: f64, stay_hit: f64 }
fn count(e: &Engine, m: &[T], x: usize, s: &mut Sum) {
    let y = 1 - x;
    let see = |t: &T| can_see(&e.rules, &e.map, t.pos[0], t.pos[1]);
    s.games += 1.0;
    let mut born: HashMap<(P, P), bool> = HashMap::new();
    let mut still: Option<(P, usize)> = None;
    for t in 0..m.len() - 1 {
        let (a, b) = (&m[t], &m[t + 1]);
        let hidden = !see(a);
        s.ticks += 1.0;
        s.hidden += hidden as u8 as f64;
        for q in &b.shots[y] { if !a.shots[y].contains(q) && !born.contains_key(q) { born.insert(*q, hidden); s.fired[!hidden as usize] += 1.0; } }
        // our own shot from cover: how long do we stay where it came from
        for q in &b.shots[x] { if !a.shots[x].contains(q) && hidden { still = Some((a.pos[x], t)); s.shots_h += 1.0; } }
        if let Some((p, k)) = still {
            if b.pos[x] == p && t < k + 8 { s.stay += 1.0; if a.hp[x] - b.hp[x] >= 10 { s.stay_hit += 1.0; } } else { still = None; }
        }
        let drop = a.hp[x] - b.hp[x];
        if drop > 0 {
            let gone: Vec<bool> = a.shots[y].iter().filter(|q| !b.shots[y].contains(q)).filter_map(|q| born.get(q).copied()).collect();
            if drop >= 12 && !gone.is_empty() { s.lost[!gone[0] as usize] += 12.0; s.lost[2] += (drop - 12) as f64; } else { s.lost[2] += drop as f64; }
        }
    }
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mut s = Sum::default();
    let mut each = Vec::new();
    for f in &a {
        if f.ends_with(".own") {
            for g in Game::read_all(&std::fs::read(f).unwrap()) {
                let e = Engine::shipped(&g.map);
                let mut by: HashMap<i32, [Option<usize>; 2]> = HashMap::new();
                g.recs.iter().enumerate().for_each(|(i, r)| by.entry(r.tick).or_default()[r.me as usize] = Some(i));
                let mut t = 0;
                let mut m = Vec::new();
                while let Some([Some(p), Some(q)]) = by.get(&t) {
                    let mut v = T::default();
                    for (x, i) in [*p, *q].into_iter().enumerate() {
                        let st = &g.recs[i].s;
                        v.pos[x] = st.fighters[x].pos;
                        v.hp[x] = st.fighters[x].hp;
                        v.shots[x] = st.projectiles().iter().filter(|q| q.owner as usize == x || q.owner as usize == x + 1).filter(|q| q.owner as usize == st.projectiles().iter().map(|_| x).next().unwrap()).map(|q| (q.origin, q.target)).collect();
                    }
                    m.push(v);
                    t += 1;
                }
                if m.len() < 20 { continue; }
                for x in 0..2 { count(&e, &m, x, &mut s); }
            }
        } else {
            let r = victris_engine::replay::parse_replay(&std::fs::read_to_string(f).unwrap()).unwrap();
            let mut st = r.engine.new_match(r.seed);
            let mut m = Vec::new();
            for t in &r.ticks {
                if st.result.is_some() { break; }
                m.push(T { pos: [st.fighters[0].pos, st.fighters[1].pos], hp: [st.fighters[0].hp, st.fighters[1].hp], shots: [0, 1].map(|x| st.projectiles().iter().filter(|q| q.owner as usize == x).map(|q| (q.origin, q.target)).collect()), dealt: [0; 2] });
                r.engine.step(&mut st, &t.turns);
            }
            m.push(T { pos: [st.fighters[0].pos, st.fighters[1].pos], hp: [st.fighters[0].hp, st.fighters[1].hp], shots: [0, 1].map(|x| st.projectiles().iter().filter(|q| q.owner as usize == x).map(|q| (q.origin, q.target)).collect()), dealt: [0; 2] });
            for x in 0..2 { let mut z = Sum::default(); count(&r.engine, &m, x, &mut z); each.push((f.clone(), x, z)); }
        }
    }
    let say = |n: &str, s: &Sum| println!("{n}: {} sides, ticks {:.0}, hidden {:.2}; shots at it: fired hidden {:.1}, in sight {:.1}; hp lost: to shots fired hidden {:.1}, in sight {:.1}, else {:.1}; own shots from cover {:.1}, ticks stood on that tile after {:.2} a shot, hit there {:.3} a shot",
        s.games, s.ticks / s.games, s.hidden / s.ticks, s.fired[0] / s.games, s.fired[1] / s.games, s.lost[0] / s.games, s.lost[1] / s.games, s.lost[2] / s.games, s.shots_h / s.games, s.stay / s.shots_h.max(1.0), s.stay_hit / s.shots_h.max(1.0));
    if s.games > 0.0 { say("lesson games", &s); }
    for (f, x, z) in &each { say(&format!("{} seat {x}", f.rsplit('/').next().unwrap()), z); }
}
