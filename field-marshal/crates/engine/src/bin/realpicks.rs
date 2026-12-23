//! realpicks MAP OUT NETS LIST: how truly each network judges health pads and the closing zone in real games, for grading only. One line a side for every
//! turn in which a health pad was taken (`pick` 1 by this side, -1 by the other; `gain` the hp it really gave) with the value before (v) and after it (w),
//! and for every fourth turn (`pick` 0). `out`, `oout`: tiles this side and the other stand outside the zone (below 0: inside); `pads`: health pads full.
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::observe::can_see;
use victris_engine::pvnet::PvNet;
use victris_engine::replay::parse_replay;
use victris_engine::state::Since;
use victris_engine::events::Event;
use victris_engine::geom::chebyshev;
use victris_engine::map::PadKind;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let nets: Vec<PvNet> = a[2].split(',').map(|f| PvNet::load(std::path::Path::new(f)).unwrap()).collect();
    let list = std::fs::read_to_string(&a[3]).unwrap();
    let files: Vec<&str> = list.lines().collect();
    let mut out = std::io::BufWriter::new(std::fs::File::create(&a[1]).unwrap());
    let names = |c: &str| (0..nets.len()).map(|i| format!("{c}{i}")).collect::<Vec<_>>().join(" ");
    writeln!(out, "game me tick hp ohp z name oname sight pick gain out oout pads {} {}", names("v"), names("w")).unwrap();
    let (next, lines, used) = (AtomicUsize::new(0), Mutex::new(Vec::new()), AtomicUsize::new(0));
    std::thread::scope(|sc| for _ in 0..3 { sc.spawn(|| loop {
        let Some(f) = files.get(next.fetch_add(1, Relaxed)) else { break };
        let Ok(text) = std::fs::read_to_string(f) else { continue };
        if !text.lines().next().is_some_and(|h| h.contains(&format!("\"map\":\"{}\"", a[0]))) { continue; }
        let Ok(r) = parse_replay(&text) else { continue };
        let Some(end) = &r.result else { continue };
        let z = match end.winner { Some(1) => 1.0f32, Some(2) => -1.0, _ => 0.0 };
        let e = &r.engine;
        let mut s = e.new_match(r.seed);
        let mut k = [Since::new(0), Since::new(1)];
        let (mut o, mut ev) = (String::new(), Vec::new());
        let id = std::path::Path::new(f).file_stem().unwrap().to_string_lossy().split('_').next().unwrap().trim_start_matches('g').to_string();
        for t in &r.ticks {
            if s.result.is_some() { break; }
            let p = [s.fighters[0].pos, s.fighters[1].pos];
            for x in 0..2 { k[x].look(&e.rules, &e.map, s.tick, p[x], Some(p[1 - x])); }
            let (before, clocks) = (s, k);
            ev.clear();
            e.step_events(&mut s, &t.turns, &mut ev);
            let q = |f: &victris_engine::state::State| [0, 1].map(|x| chebyshev(f.fighters[x].pos, e.map.center) - f.zone_radius);
            let sight = can_see(&e.rules, &e.map, p[0], p[1]) as i32;
            let hurt = |x: usize| ev.iter().map(|v| match v {
                Event::Hit { target, damage, .. } | Event::WallSlam { target, damage, .. } if *target as usize == x + 1 => *damage,
                Event::ZoneDamage { fighter, damage } if *fighter as usize == x + 1 => *damage,
                Event::Collision { fighters, damage, .. } if fighters.contains(&(x as u8 + 1)) => *damage,
                _ => 0,
            }).sum::<i32>();
            let mut rows: Vec<(i32, i32)> = ev.iter().filter_map(|v| match v {
                Event::Pickup { fighter, kind: PadKind::Health, .. } => { let x = *fighter as usize - 1; Some((if x == 0 { 1 } else { -1 }, s.fighters[x].hp - before.fighters[x].hp + hurt(x))) }
                _ => None,
            }).collect();
            if before.tick % 4 == 0 { rows.push((0, 0)); }
            if rows.is_empty() || s.result.is_some() { continue; }
            let o2 = q(&before);
            let full = e.map.pads.iter().enumerate().filter(|(i, d)| d.kind == PadKind::Health && before.pads[*i].available).count();
            for (pick, gain) in rows {
                for x in 0..2 {
                    let (mut b, mut c) = (before, s);
                    b.since = clocks[x];
                    c.since = clocks[x];
                    let sign = if x == 0 { 1.0 } else { -1.0 };
                    o += &format!("{id} {x} {} {} {} {} {} {} {sight} {} {gain} {} {} {full}", before.tick, before.fighters[x].hp, before.fighters[1 - x].hp, z * sign, r.bots[x].replace(' ', "_"), r.bots[1 - x].replace(' ', "_"), pick * sign as i32, o2[x], o2[1 - x]);
                    for n in &nets { o += &format!(" {:.4}", n.eval(e, &b).v0 * sign); }
                    for n in &nets { o += &format!(" {:.4}", if pick == 0 { 0.0 } else { n.eval(e, &c).v0 * sign }); }
                    o.push('\n');
                }
            }
        }
        used.fetch_add(1, Relaxed);
        lines.lock().unwrap().push(o);
    }); });
    for l in lines.into_inner().unwrap() { out.write_all(l.as_bytes()).unwrap(); }
    println!("{} games of {}", used.into_inner(), files.len());
}
