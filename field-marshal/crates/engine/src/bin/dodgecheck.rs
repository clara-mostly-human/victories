//! dodgecheck MAP FILES.own...: `ways_out` against the rules of the game itself, played out with the engine, on positions of self-play games with one shot of the other in sight.
use victris_engine::events::Event;
use victris_engine::observe::can_see;
use victris_engine::ownlog::Game;
use victris_engine::pvsearch::{gets_out, ways_out};
use victris_engine::turn::{DirIn, RawTurn};
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = &Engine::shipped(&a[0]);
    let (mut n, mut same, mut none, mut wrong, mut parts, mut time, mut asked) = (0, 0, 0, 0, [0u32; 4], 0.0, 0);
    for f in &a[1..] {
        for g in Game::read_all(&std::fs::read(f).unwrap()) {
            for r in &g.recs {
                let o = r.me as usize;
                let mut s = r.s;
                s.result = None;
                let t0 = std::time::Instant::now();
                let _ = std::hint::black_box(ways_out(e, &s, o));
                time += t0.elapsed().as_secs_f64();
                asked += 1;
                let l: Vec<_> = s.projectiles().iter().filter(|p| p.owner as usize != o).copied().collect();
                if l.len() != 1 || !can_see(&e.rules, &e.map, s.fighters[o].pos, l[0].pos) || s.fighters[o].state != victris_engine::FState::Idle { continue; }
                s.n_areas = 0;
                let id = l[0].id;
                let got = ways_out(e, &s, o);
                let hit = |ev: &[Event]| ev.iter().enumerate().any(|(n, y)| matches!(y, Event::Hit { .. }) && matches!(ev.get(n + 1), Some(Event::ProjectileEnd { projectile, .. }) if *projectile == id));
                let mut want = [false; 17];
                for m in 0..17 {
                    let t = match m { 0 => RawTurn::IDLE, 1..=8 => RawTurn::step(m as u8 - 1), _ => RawTurn { dash: DirIn::Dir(m as u8 - 9), ..RawTurn::IDLE } };
                    let (mut v, mut ev, mut pair) = (s, Vec::new(), [RawTurn::IDLE; 2]);
                    pair[o] = t;
                    e.step_events(&mut v, &pair, &mut ev);
                    want[m] = !hit(&ev) && (v.result.is_some() || !v.projectiles().iter().any(|p| p.id == id) || gets_out(e, &v, o, id, 8, &mut Vec::new()));
                }
                // hit where it stands?
                let mut v = s;
                let mut stands = false;
                for _ in 0..9 { let mut ev = Vec::new(); e.step_events(&mut v, &[RawTurn::IDLE; 2], &mut ev); if hit(&ev) { stands = true; break; } if v.result.is_some() { break; } }
                n += 1;
                let want = if stands && want.contains(&true) { Some(want) } else { None };
                if want.is_none() && got.is_none() { none += 1; }
                if want == got { same += 1; } else {
                    wrong += 1;
                    if let (Some(w), Some(g)) = (want, got) { for m in 0..17 { if w[m] != g[m] { parts[if m == 0 { 0 } else if m < 9 { 1 } else { 2 }] += 1; } } } else { parts[3] += 1; }
                    if wrong <= 5 { println!("other at {:?}, tiles {:?}", s.fighters[1 - o].pos, { let mut p = l[0]; let mut t = Vec::new(); (0..6).map(|_| { let f = victris_engine::step::fly_on(&e.map, &mut p, &mut t); (t.clone(), f) }).take_while(|t| t.1).collect::<Vec<_>>() }); println!("tick {} side {o} at {:?} cd {} {} shot {:?} to {:?} at {:?}: want {:?} got {:?}", s.tick, s.fighters[o].pos, s.fighters[o].cd_move, s.fighters[o].cd_dash, l[0].origin, l[0].target, l[0].pos, want.map(|w| w.map(|b| b as u8)), got.map(|w| w.map(|b| b as u8))); }
                }
            }
        }
    }
    println!("{n} positions, {same} the same ({none} of them without a choice to make), {wrong} not (idle {}, step {}, dash {}, one of them none {}); {:.2} us each over {asked}", parts[0], parts[1], parts[2], parts[3], time * 1e6 / asked as f64);
}
