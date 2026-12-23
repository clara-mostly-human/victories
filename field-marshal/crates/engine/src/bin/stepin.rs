//! stepin LIST NET MAP LINES EVERY: turns of real games with both in sight at 3 to 4 tiles and the shooter's gun loaded: what the search of LINES lines does there, without and with the
//! dodge rule (`PvConfig::dodge`), for songbird's seat and for ours, and what was really done. One line a side and way.
use std::sync::{atomic::{AtomicUsize, Ordering::Relaxed}, Mutex};
use victris_engine::observe::can_see;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{PvConfig, Search};
use victris_engine::replay::parse_replay;
use victris_engine::turn::{AttackIn, DirIn};
use victris_engine::{Engine, RawTurn, State};
const KINDS: [&str; 8] = ["shot standing", "shot stepping in", "shot stepping aside", "shot stepping back", "shot with a dash", "frost", "repulsor", "no attack"];
fn kind(e: &Engine, s: &State, x: usize, t: &RawTurn) -> usize {
    match t.attack {
        AttackIn::None => 7,
        AttackIn::Named { attack, .. } => match e.rules.attacks[attack as usize].name.as_str() {
            "ranged" if t.dash != DirIn::None => 4,
            "ranged" => match t.mv {
                DirIn::Dir(d) => {
                    let gap = |p: [i32; 2]| { let q = s.fighters[1 - x].pos; (p[0] - q[0]).abs().max((p[1] - q[1]).abs()) };
                    let to = victris_engine::geom::add(s.fighters[x].pos, victris_engine::geom::DIR_VEC[d as usize & 7]);
                    let (a, b) = (gap(s.fighters[x].pos), gap(to));
                    if e.map.step_blocked(s.fighters[x].pos, d as u8 & 7) || s.fighters[x].cd_move != 0 { 0 } else if b < a { 1 } else if b == a { 2 } else { 3 }
                }
                _ => 0,
            },
            "frostburst" => 5,
            _ => 6,
        },
        _ => 7,
    }
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let net = PvNet::load(std::path::Path::new(&a[1])).unwrap();
    let e: &'static Engine = Box::leak(Box::new(Engine::shipped(&a[2])));
    let (lines, every): (u32, usize) = (a[3].parse().unwrap(), a[4].parse().unwrap());
    let mut q: Vec<(State, usize, bool, RawTurn)> = Vec::new();
    let mut n = 0;
    for l in std::fs::read_to_string(&a[0]).unwrap().lines() {
        let r = parse_replay(&std::fs::read_to_string(l.split(' ').next().unwrap()).unwrap()).unwrap();
        if r.engine.map.name != a[2] { continue }
        let sb = r.bots.iter().position(|n| n.contains("songbird")).unwrap();
        let mut s = r.engine.new_match(r.seed);
        for t in &r.ticks {
            if s.result.is_some() { break }
            let (p, o) = (s.fighters[0].pos, s.fighters[1].pos);
            let d = (p[0] - o[0]).abs().max((p[1] - o[1]).abs());
            if (3..=4).contains(&d) && can_see(&e.rules, &e.map, p, o) {
                for x in 0..2 {
                    let gun = e.rules.attacks.iter().position(|a| a.name == "ranged").unwrap();
                    let f = &s.fighters[x];
                    if f.state == victris_engine::FState::Idle && f.cd_attack[gun] == 0 {
                        n += 1;
                        if n % every == 0 { q.push((s, x, x == sb, t.turns[x])); }
                    }
                }
            }
            r.engine.step(&mut s, &t.turns);
        }
    }
    let (next, sum) = (AtomicUsize::new(0), Mutex::new([[[[0u32; 8]; 3]; 2]; 2]));
    std::thread::scope(|sc| for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) { sc.spawn(|| while let Some((s, x, sb, real)) = q.get(next.fetch_add(1, Relaxed)) {
        let mut k = [kind(e, s, *x, real), 0, 0];
        for on in [false, true] {
            let mut f = Search::new(e, &net, PvConfig { lead_at: 256, corner: [2; 2], reach: true, whole: true, dodge: on, ..Default::default() });
            f.iterate(s, lines);
            k[1 + on as usize] = kind(e, s, *x, &f.best(*x));
        }
        let can = s.fighters[1 - x].cd_dash == 0;
        let mut g = sum.lock().unwrap();
        for i in 0..3 { g[*sb as usize][can as usize][i][k[i]] += 1; }
    }); });
    let g = sum.lock().unwrap();
    for sb in 0..2 { for can in 0..2 {
        let n: u32 = g[sb][can][0].iter().sum();
        println!("{} {}, target's dash {}: {n} turns", a[2], ["our seat", "songbird's seat"][sb], ["gone", "ready"][can]);
        for i in 0..3 { println!("  {:16}{}", ["really", "search", "with the rule"][i], (0..8).map(|k| format!("{} {:.0}%", KINDS[k], g[sb][can][i][k] as f64 * 100.0 / n.max(1) as f64)).collect::<Vec<_>>().join(", ")); }
    } }
}
