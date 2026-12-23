//! padslope MAP NET DIR...: what is it worth to be nearer to a power pad in the first 20 ticks, in the results and in the network's value? A line a
//! game at ticks 6, 8, 10, 12, 14, 16 and 18: tick, for fighter 0 less fighter 1: ticks too late for tick 20 on foot, dash not ready for tick 20, the
//! value (mean of both sides'), the result, and the value with fighter 0 (then 1) one tile nearer to its pad.
use std::collections::HashMap;
use victris_engine::map::PadKind;
use victris_engine::ownlog::Game;
use victris_engine::pvnet::PvNet;
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let net = PvNet::load(std::path::Path::new(&a[1])).unwrap();
    let pads: Vec<[i32; 2]> = e.map.pads.iter().filter(|p| p.kind == PadKind::Power).map(|p| p.pos).collect();
    let far = |a: [i32; 2], b: [i32; 2]| (a[0] - b[0]).abs().max((a[1] - b[1]).abs());
    for f in a[2..].iter().flat_map(|d| std::fs::read_dir(d).unwrap().flatten().map(|f| f.path())).filter(|f| f.extension().is_some_and(|x| x == "own")) {
        for mut g in Game::read_all(&std::fs::read(f).unwrap()) {
            g.recs.retain(|r| r.tick <= 18);
            g.with_since(&e);
            let by: HashMap<(i32, usize), usize> = g.recs.iter().enumerate().map(|(i, r)| ((r.tick, r.me as usize), i)).collect();
            for t in [6, 8, 10, 12, 14, 16, 18] {
                let (Some(i), Some(j)) = (by.get(&(t, 0)), by.get(&(t, 1))) else { continue };
                let (mut late, mut spent, mut v, mut near) = ([0; 2], [0; 2], 0.0, 0.0);
                for (x, k) in [(0usize, *i), (1, *j)] {
                    let s = &g.recs[k].s;
                    let me = s.fighters[x];
                    let sign = if x == 0 { 1.0 } else { -1.0 };
                    let pad = *pads.iter().min_by_key(|p| far(**p, me.pos)).unwrap();
                    late[x] = (far(pad, me.pos) * e.rules.move_cooldown - (20 - t)).max(0);
                    spent[x] = (t + me.cd_dash > 20) as i32;
                    let v0 = net.eval(&e, s).v0;
                    v += v0 / 2.0;
                    let mut n = *s;
                    for c in 0..2 { n.fighters[x].pos[c] += (pad[c] - me.pos[c]).signum(); }
                    if !e.map.is_wall(n.fighters[x].pos) && far(pad, me.pos) > 0 { near += (net.eval(&e, &n).v0 - v0) * sign / 2.0; }
                }
                println!("{t} {} {} {v:.4} {} {near:.4}", late[0] - late[1], spent[0] - spent[1], g.z);
            }
        }
    }
}
