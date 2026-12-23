//! frostaim LIST TO: "FILE SEAT" a line (replays): the frosts SEAT threw up to tick TO. A line each: tick, tick it goes off | tiles from its middle to the other (at the throw, as it goes off), to the nearest power pad |
//! is the other in sight at the throw, is the other's dash ready | does it cover a power pad, does it hit | tiles from the thrower to the nearest power pad at the throw and as it goes off, the same of the other
use victris_engine::map::PadKind;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let to: i32 = a[1].parse().unwrap();
    for l in std::fs::read_to_string(&a[0]).unwrap().lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        let x = w[1].parse::<usize>().unwrap();
        let r = parse_replay(&std::fs::read_to_string(w[0]).unwrap()).unwrap();
        let e = &r.engine;
        let pads: Vec<[i32; 2]> = e.map.pads.iter().filter(|p| p.kind == PadKind::Power).map(|p| p.pos).collect();
        let d = |p: [i32; 2], q: [i32; 2]| (p[0] - q[0]).abs().max((p[1] - q[1]).abs());
        let far = |p: [i32; 2]| pads.iter().map(|q| d(p, *q)).min().unwrap();
        let mut s = e.new_match(r.seed);
        let mut v = vec![s];
        for t in &r.ticks { if s.result.is_some() || s.tick > to + 12 { break; } e.step(&mut s, &t.turns); v.push(s); }
        let mut seen = std::collections::HashSet::new();
        for t in 0..v.len() {
            for f in v[t].areas().iter().filter(|f| f.owner as usize == x && f.launched_tick <= to) {
                if !seen.insert(f.id) { continue; }
                let (at, off) = (f.launched_tick as usize, f.explodes_tick as usize);
                let (Some(p), Some(q)) = (v.get(at), v.get(off + 1).or(v.get(off))) else { continue };
                let before = &v[off.min(v.len() - 1)];
                let o = 1 - x;
                let hit = v.iter().skip(off).take(2).any(|z| z.fighters[o].hp < before.fighters[o].hp) && d(f.pos, before.fighters[o].pos) <= 2 && d(f.pos, q.fighters[o].pos) <= 1;
                println!("{at} {off} | {} {} {} | {} {} | {} {} | {} {} {} {}", d(f.pos, p.fighters[o].pos), d(f.pos, before.fighters[o].pos), far(f.pos), can_see(&e.rules, &e.map, p.fighters[x].pos, p.fighters[o].pos) as u8,
                    (p.fighters[o].cd_dash == 0) as u8, (far(f.pos) <= 1) as u8, hit as u8, far(p.fighters[x].pos), far(before.fighters[x].pos), far(p.fighters[o].pos), far(before.fighters[o].pos));
            }
        }
    }
}
