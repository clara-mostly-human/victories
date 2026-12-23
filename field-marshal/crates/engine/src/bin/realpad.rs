//! realpad MAP NET LIST: real games at tick 20, as the first power pads fill: is the network's value right about standing on one? A line a game and
//! side: game, bot, the other, on a power pad, the other on one, dash ready, the other's, hp lead, the value (this side's), the value were this side
//! on the nearest power pad and nothing else changed, the value with 10 hp more, the result, the hp lead at ticks 40, 60 and 80, tiles to the pad.
use victris_engine::map::PadKind;
use victris_engine::pvnet::PvNet;
use victris_engine::replay::parse_replay;
use victris_engine::state::Since;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let net = PvNet::load(std::path::Path::new(&a[1])).unwrap();
    for f in std::fs::read_to_string(&a[2]).unwrap().lines() {
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        if !text.lines().next().is_some_and(|h| h.contains(&format!("\"map\":\"{}\"", a[0]))) { continue; }
        let Ok(r) = parse_replay(&text) else { continue };
        let Some(end) = &r.result else { continue };
        let z = match end.winner { Some(1) => 1, Some(2) => -1, _ => 0 };
        let e = &r.engine;
        let pads: Vec<[i32; 2]> = e.map.pads.iter().filter(|p| p.kind == PadKind::Power).map(|p| p.pos).collect();
        let mut s = e.new_match(r.seed);
        let mut k = [Since::new(0), Since::new(1)];
        let mut at20 = None;
        let mut lead = [0; 3];
        for t in &r.ticks {
            if s.result.is_some() { break; }
            let p = [s.fighters[0].pos, s.fighters[1].pos];
            for x in 0..2 { k[x].look(&e.rules, &e.map, s.tick, p[x], Some(p[1 - x])); }
            if s.tick == 20 { at20 = Some((s, k)); }
            for (i, q) in [40, 60, 80].iter().enumerate() { if s.tick <= *q { lead[i] = s.fighters[0].hp - s.fighters[1].hp; } }
            e.step(&mut s, &t.turns);
        }
        let Some((q, k)) = at20 else { continue };
        let far = |a: [i32; 2], b: [i32; 2]| (a[0] - b[0]).abs().max((a[1] - b[1]).abs());
        let id = std::path::Path::new(f).file_stem().unwrap().to_string_lossy().to_string();
        for x in 0..2 {
            let sign = if x == 0 { 1 } else { -1 };
            let v = |h: &dyn Fn(&mut victris_engine::State)| { let mut n = q; n.since = k[x]; h(&mut n); net.eval(e, &n).v0 * sign as f32 };
            let (me, o) = (q.fighters[x], q.fighters[1 - x]);
            let pad = pads.iter().filter(|p| **p != o.pos).min_by_key(|p| far(**p, me.pos)).copied().unwrap();
            println!("{id} {} {} {} {} {} {} {} {:.4} {:.4} {:.4} {} {} {} {} {}", r.bots[x].replace(' ', "_"), r.bots[1 - x].replace(' ', "_"), pads.contains(&me.pos) as u8, pads.contains(&o.pos) as u8,
                (me.cd_dash <= 0) as u8, (o.cd_dash <= 0) as u8, me.hp - o.hp, v(&|_| {}), v(&|n| n.fighters[x].pos = pad), v(&|n| n.fighters[x].hp += 10), z * sign, lead[0] * sign, lead[1] * sign, lead[2] * sign, far(pad, me.pos));
        }
    }
}
