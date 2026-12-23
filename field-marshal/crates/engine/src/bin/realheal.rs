//! realheal LIST: on real games, map by map: how often a fighter is out of the other's sight, and in what share of those ticks it has taken a
//! health or a power pad since it was last seen (then a bot that leaves its hp as last seen is wrong). LIST: replay files (unpacked), one a line.
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::map::PadKind;
use victris_engine::observe::can_see;
use victris_engine::replay::parse_replay;

fn main() {
    let list = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    let files: Vec<&str> = list.lines().collect();
    let next = AtomicUsize::new(0);
    // games, sides' ticks, out of sight, healed since last seen, powered up since last seen, health pads taken, of these out of sight
    let all: Mutex<BTreeMap<String, [u64; 7]>> = Mutex::new(BTreeMap::new());
    std::thread::scope(|sc| for _ in 0..2 { sc.spawn(|| while let Some(f) = files.get(next.fetch_add(1, Relaxed)) {
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        let Ok(r) = parse_replay(&text) else { continue };
        let e = &r.engine;
        let mut s = e.new_match(r.seed);
        let mut ev = Vec::new();
        let mut n = [1u64, 0, 0, 0, 0, 0, 0];
        let mut got = [[false; 2]; 2];
        for t in &r.ticks {
            if s.result.is_some() { break; }
            let was = s;
            e.step_events(&mut s, &t.turns, &mut ev);
            for x in 0..2 {
                let hid = !can_see(&e.rules, &e.map, s.fighters[1 - x].pos, s.fighters[x].pos);
                n[1] += 1;
                if !hid { got[x] = [false; 2]; }
                for (i, d) in e.map.pads.iter().enumerate() {
                    if was.pads[i].available && !s.pads[i].available && s.fighters[x].pos == d.pos {
                        if d.kind == PadKind::Health { n[5] += 1; n[6] += hid as u64; }
                        if hid { got[x][(d.kind == PadKind::Power) as usize] = true; }
                    }
                }
                if hid { n[2] += 1; n[3] += got[x][0] as u64; n[4] += got[x][1] as u64; }
            }
        }
        let mut all = all.lock().unwrap();
        all.entry(e.map.name.clone()).or_default().iter_mut().zip(n).for_each(|(a, b)| *a += b);
    }); });
    for (m, n) in all.into_inner().unwrap() {
        let g = n[0] as f64;
        println!("{m}: {} games; out of sight {:.1}% of a side's ticks; of those healed since last seen {:.1}%, powered up {:.1}%; health pads {:.2} a game, {:.0}% of them out of sight",
            n[0], 100.0 * n[2] as f64 / n[1] as f64, 100.0 * n[3] as f64 / n[2].max(1) as f64, 100.0 * n[4] as f64 / n[2].max(1) as f64, n[5] as f64 / g, 100.0 * n[6] as f64 / n[5].max(1) as f64);
    }
}
