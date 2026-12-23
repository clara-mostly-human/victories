//! powerworth MAP NET EACH OUT DIR...: does the network's value know what the power-up and an early place on its pad are worth? One line for every
//! EACH-th turn of the lesson games, and for every turn at ticks 5, 12 and 19: game, tick, seen or hidden, who has the power-up as this side
//! believes (0 nobody, 1 this side, 2 the other, 3 both), ticks of it left (the longer), on a power pad, dash ready, tiles apart, the value (this
//! side's), the result, the hp this side gains on the other in the next 20 ticks. Give games the network was not taught on.
use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::map::PadKind;
use victris_engine::observe::can_see;
use victris_engine::ownlog::Game;
use victris_engine::pvnet::PvNet;
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let net = PvNet::load(std::path::Path::new(&a[1])).unwrap();
    let each: usize = a[2].parse().unwrap();
    let mut games: Vec<Game> = a[4..].iter().flat_map(|d| std::fs::read_dir(d).unwrap().flatten().map(|f| f.path())).filter(|f| f.extension().is_some_and(|x| x == "own"))
        .flat_map(|f| Game::read_all(&std::fs::read(f).unwrap())).collect();
    games.iter_mut().for_each(|g| g.with_since(&e));
    let (next, lines) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|sc| for _ in 0..2 { sc.spawn(|| loop {
        let i = next.fetch_add(1, Relaxed);
        let Some(g) = games.get(i) else { break };
        let hp: HashMap<(i32, usize), i32> = g.recs.iter().map(|r| ((r.tick, r.me as usize), r.s.fighters[r.me as usize].hp)).collect();
        let last = g.recs.iter().map(|r| r.tick).max().unwrap_or(0);
        let at = |t: i32, x: usize| {
            if t > last && (g.z as i32) * (if x == 0 { 1 } else { -1 }) < 0 { return 0; }
            (0..60).find_map(|k| hp.get(&(t.min(last) - k, x)).copied()).unwrap_or(0)
        };
        let mut o = String::new();
        for (j, r) in g.recs.iter().enumerate() {
            if (j + i) % each != 0 && ![5, 12, 19].contains(&r.tick) { continue; }
            let (x, s) = (r.me as usize, &r.s);
            let (f, q) = (&s.fighters[x], &s.fighters[1 - x]);
            let sign = if x == 0 { 1.0 } else { -1.0 };
            let lead = |t: i32| at(t, x) - at(t, 1 - x);
            let left = |f: i32| if f > s.tick { f - s.tick } else { 0 };
            let on = (left(f.power_until) > 0) as u8 + 2 * (left(q.power_until) > 0) as u8;
            o += &format!("{} {} {} {on} {} {} {} {} {:.4} {} {}\n", g.id, r.tick, can_see(&e.rules, &e.map, f.pos, q.pos) as u8, left(f.power_until).max(left(q.power_until)),
                e.map.pads.iter().any(|p| p.kind == PadKind::Power && p.pos == f.pos) as u8, (f.cd_dash <= 0) as u8,
                (f.pos[0] - q.pos[0]).abs().max((f.pos[1] - q.pos[1]).abs()), net.eval(&e, s).v0 * sign, g.z as f32 * sign, lead(r.tick + 20) - lead(r.tick));
        }
        lines.lock().unwrap().push(o);
    }); });
    let mut out = std::io::BufWriter::new(std::fs::File::create(&a[3]).unwrap());
    for l in lines.into_inner().unwrap() { out.write_all(l.as_bytes()).unwrap(); }
}
