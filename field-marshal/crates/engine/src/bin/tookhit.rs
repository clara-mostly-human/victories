//! tookhit MAP FILES.own...: does a side still take a hit on purpose where it pays? Turns of self-play games in which a side sees a shot that would hit it where it stands and could still get
//! out (`ways_out`, on the position as it believed it). A line a turn: tick, side, the part of its search's earned shares on turns that do NOT get it out, did it make such a turn, hp lost in
//! the next 6 ticks, hp the other lost in them, was it on a power or health pad that was full (or got the power-up) within 3 ticks, did the other end up pushed (two tiles or more a tick
//! without a dash) within 3 ticks.
use std::collections::HashMap;
use victris_engine::geom::DIR_VEC;
use victris_engine::ownlog::Game;
use victris_engine::pvnet::ATTACKS;
use victris_engine::pvsearch::ways_out;
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = &Engine::shipped(&a[0]);
    for f in &a[1..] {
        for (gi, g) in Game::read_all(&std::fs::read(f).unwrap()).into_iter().enumerate() {
            let by: HashMap<(i32, usize), usize> = g.recs.iter().enumerate().map(|(i, r)| ((r.tick, r.me as usize), i)).collect();
            let own = |t: i32, x: usize| by.get(&(t, x)).map(|i| g.recs[*i].s.fighters[x]);
            for r in g.recs.iter().filter(|r| r.kind != 0) {
                let (x, t) = (r.me as usize, r.tick);
                let mut s = r.s;
                s.result = None;
                let Some(out) = ways_out(e, &s, x) else { continue };
                if out.iter().all(|b| *b) { continue; }
                let (Some(p), Some(q)) = (own(t, x), own(t + 1, x)) else { continue };
                let all: f32 = r.pol.iter().map(|v| *v as f32).sum();
                if all <= 0.0 { continue; }
                let bad: f32 = r.pol.iter().enumerate().filter(|(c, _)| !out[c / ATTACKS]).map(|(_, v)| *v as f32).sum::<f32>() / all;
                let d = [(q.pos[0] - p.pos[0]).signum(), (q.pos[1] - p.pos[1]).signum()];
                let feet = DIR_VEC.iter().position(|w| *w == d).map_or(0, |d| if q.cd_dash > p.cd_dash { 9 + d } else { 1 + d });
                let end = (0..=6).rev().find_map(|k| own(t + k, x).zip(own(t + k, 1 - x))).unwrap();
                let o = own(t, 1 - x).unwrap_or(r.s.fighters[1 - x]);
                let pad = (1..=3).any(|k| own(t + k, x).is_some_and(|f| f.power_until > p.power_until.max(t) || f.hp > p.hp));
                let push = (0..3).any(|k| own(t + k, 1 - x).zip(own(t + k + 1, 1 - x)).is_some_and(|(a, b)| (a.pos[0] - b.pos[0]).abs().max((a.pos[1] - b.pos[1]).abs()) >= 2 && b.cd_dash <= a.cd_dash));
                println!("{gi} {t} {x} {bad:.3} {} {} {} {} {}", !out[feet] as u8, p.hp - end.0.hp, o.hp - end.1.hp, pad as u8, push as u8);
            }
        }
    }
}
