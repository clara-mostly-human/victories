//! realvalue MAP OUT NETS LIST: the value of each network (NETS: files with commas between) in real games beside their results, for grading only.
//! LIST: replay files (unpacked), one a line. Every fourth turn from both seats, `sight` 1 with the other in sight; `free`: free power pads this side can
//! surely take less those the other can, `power`: 1 with this side's power-up on, less 1 with the other's.
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::observe::can_see;
use victris_engine::pvnet::PvNet;
use victris_engine::replay::parse_replay;
use victris_engine::state::Since;
use victris_engine::map::PadKind;
use victris_engine::padrace::PadRaces;
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let nets: Vec<PvNet> = a[2].split(',').map(|f| PvNet::load(std::path::Path::new(f)).unwrap()).collect();
    let races = PadRaces::new(&Engine::shipped(&a[0]), PadKind::Power);
    let list = std::fs::read_to_string(&a[3]).unwrap();
    let files: Vec<&str> = list.lines().collect();
    let mut out = std::io::BufWriter::new(std::fs::File::create(&a[1]).unwrap());
    writeln!(out, "game me tick lead z name oname sight free power {}", (0..nets.len()).map(|i| format!("v{i}")).collect::<Vec<_>>().join(" ")).unwrap();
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
            if s.tick % 4 == 0 {
                let sight = can_see(&e.rules, &e.map, p[0], p[1]) as i32;
                let free: i32 = races.standings(e, &s).unwrap_or_default().iter().filter(|v| v.left == 0).map(|v| match v.sure { Some(0) => 1, Some(1) => -1, _ => 0 }).sum();
                let on = |i: usize| (s.fighters[i].power_until > s.tick) as i32;
                let power = on(0) - on(1);
                for x in 0..2 {
                    let mut q = s;
                    q.since = k[x];
                    let sign = if x == 0 { 1.0 } else { -1.0 };
                    o += &format!("{id} {x} {} {} {} {} {} {sight} {} {}", s.tick, s.fighters[x].hp - s.fighters[1 - x].hp, z * sign, r.bots[x].replace(' ', "_"), r.bots[1 - x].replace(' ', "_"), free * sign as i32, power * sign as i32);
                    for n in &nets { o += &format!(" {:.4}", n.eval(e, &q).v0 * sign); }
                    o.push('\n');
                }
            }
            e.step_events(&mut s, &t.turns, &mut ev);
        }
        used.fetch_add(1, Relaxed);
        lines.lock().unwrap().push(o);
    }); });
    for l in lines.into_inner().unwrap() { out.write_all(l.as_bytes()).unwrap(); }
    println!("{} games of {}", used.into_inner(), files.len());
}
