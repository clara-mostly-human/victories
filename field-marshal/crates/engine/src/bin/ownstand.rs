//! ownstand MAP LEAST FILES.own...: where and when a side stands on one tile for LEAST ticks or more: how far from a power pad, and whether any
//! power pad or (hp missing) health pad is free then, as that side believes it. A line for each tile it happens on, most ticks first.
use std::collections::BTreeMap;
use victris_engine::map::PadKind;
use victris_engine::ownlog::Game;
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let least: i32 = a[1].parse().unwrap();
    let d = |p: [i32; 2], q: [i32; 2]| (p[0] - q[0]).abs().max((p[1] - q[1]).abs());
    // stands; ticks of them; ticks with a power pad free, a health pad free with 20 hp or more missing, neither; ticks within 1, 2 to 4 of a power pad;
    // ticks outside the zone; ticks with the other in sight; stands that end as a power pad within 4 comes back or is taken
    let mut c = [0u64; 11];
    let (mut by, mut took, mut buff) = ([0u64; 4], [0u64; 2], 0u64);
    let mut all = [0u64; 3];
    let mut tiles: BTreeMap<[i32; 2], [u64; 2]> = BTreeMap::new();
    for q in a[2..].iter().flat_map(|f| Game::read_all(&std::fs::read(f).unwrap())) {
        for x in 0..2usize {
            let r: Vec<_> = q.recs.iter().filter(|r| r.me as usize == x).collect();
            let free = |i: usize, k: PadKind| e.map.pads.iter().enumerate().any(|(j, p)| p.kind == k && r[i].s.pads[j].available);
            for i in 0..r.len() {
                all[0] += 1;
                all[1] += free(i, PadKind::Power) as u64;
            }
            let mut i = 0;
            while i < r.len() {
                let p = r[i].s.fighters[x].pos;
                let mut j = i;
                while j + 1 < r.len() && r[j + 1].s.fighters[x].pos == p { j += 1; }
                let long = r[j].tick as i32 - r[i].tick as i32;
                if long >= least {
                    c[0] += 1;
                    let near = e.map.pads.iter().filter(|k| k.kind == PadKind::Power).map(|k| d(k.pos, p)).min().unwrap_or(99);
                    for k in i..=j {
                        let f = &r[k].s.fighters[x];
                        let (pw, hl) = (free(k, PadKind::Power), free(k, PadKind::Health) && f.hp <= 110);
                        c[1] += 1;
                        // the nearest free power pad: under the feet, within 2, within 6, farther
                        if let Some(m) = e.map.pads.iter().enumerate().filter(|(i, q)| q.kind == PadKind::Power && r[k].s.pads[*i].available).map(|(_, q)| d(q.pos, p)).min() {
                            by[(m > 0) as usize + (m > 2) as usize + (m > 6) as usize] += 1;
                        }
                        buff += (f.power_until > r[k].tick as i32) as u64;
                        c[2] += pw as u64;
                        c[3] += (hl && !pw) as u64;
                        c[4] += (!pw && !hl) as u64;
                        c[5] += (near <= 1) as u64;
                        c[6] += (near > 1 && near <= 4) as u64;
                        c[7] += (f.ticks_outside > 0) as u64;
                        c[8] += (r[k].kind == 1 || r[k].kind == 3) as u64;
                    }
                    // within 10 ticks after it: a power-up of its own
                    took[1] += 1;
                    took[0] += (j + 1..(j + 11).min(r.len())).any(|k| r[k].s.fighters[x].power_until > r[k - 1].s.fighters[x].power_until) as u64;
                    let t = tiles.entry(p).or_default();
                    t[0] += 1;
                    t[1] += (j - i + 1) as u64;
                }
                i = j + 1;
            }
        }
    }
    let n = c[1].max(1) as f64;
    let p = |v: u64| 100.0 * v as f64 / n;
    println!("{} stands of {least} ticks or more, {} ticks, {:.1}% of all turns: a power pad free {:.0}% (over all turns {:.0}%), else a health pad free and 20+ hp missing {:.0}%, nothing to fetch {:.0}%; a power pad within 1 {:.0}%, 2 to 4 {:.0}%, farther {:.0}%; outside the zone {:.1}%; the other in sight {:.0}%",
        c[0], c[1], 100.0 * n / all[0].max(1) as f64, p(c[2]), 100.0 * all[1] as f64 / all[0].max(1) as f64, p(c[3]), p(c[4]), p(c[5]), p(c[6]), 100.0 - p(c[5]) - p(c[6]), p(c[7]), p(c[8]));
    println!("  the nearest free power pad: under the feet {:.0}%, 1 or 2 away {:.0}%, 3 to 6 {:.0}%, farther {:.0}%; powered up {:.0}%; stands that end with a power-up within 10 ticks {} of {}", p(by[0]), p(by[1]), p(by[2]), p(by[3]), p(buff), took[0], took[1]);
    let mut t: Vec<_> = tiles.into_iter().collect();
    t.sort_by_key(|v| std::cmp::Reverse(v.1[1]));
    println!("  tiles: {}", t.iter().take(10).map(|(p, v)| format!("{p:?} {} stands {} ticks", v[0], v[1])).collect::<Vec<_>>().join(", "));
    println!("  power pads: {:?}, health pads: {:?}", e.map.pads.iter().filter(|k| k.kind == PadKind::Power).map(|k| k.pos).collect::<Vec<_>>(), e.map.pads.iter().filter(|k| k.kind == PadKind::Health).map(|k| k.pos).collect::<Vec<_>>());
}
