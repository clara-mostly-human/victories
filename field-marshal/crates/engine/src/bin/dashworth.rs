//! dashworth MAP NET EACH OUT DIR...: does the network's value know what a ready dash is worth? One line for every EACH-th turn of the lesson games:
//! seen or hidden, this side's dash reload in ticks, the network's value (this side's), its value with the dash ready and with it just spent and
//! nothing else changed, the result, and the hp this side gains on the other in the next 10 and 20 ticks. Give games the network was not taught on.
use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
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
        // each side's own hp by tick, as that side knows it
        let hp: HashMap<(i32, usize), i32> = g.recs.iter().map(|r| ((r.tick, r.me as usize), r.s.fighters[r.me as usize].hp)).collect();
        let last = g.recs.iter().map(|r| r.tick).max().unwrap_or(0);
        let at = |t: i32, x: usize| {
            if t > last && (g.z as i32) * (if x == 0 { 1 } else { -1 }) < 0 { return 0; }
            (0..60).find_map(|k| hp.get(&(t.min(last) - k, x)).copied()).unwrap_or(0)
        };
        let mut o = String::new();
        for (j, r) in g.recs.iter().enumerate() {
            if (j + i) % each != 0 { continue; }
            let (x, s) = (r.me as usize, &r.s);
            let see = can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos);
            let sign = if x == 0 { 1.0 } else { -1.0 };
            let lead = |t: i32| at(t, x) - at(t, 1 - x);
            let with = |cd: i32| { let mut n = *s; n.fighters[x].cd_dash = cd; net.eval(&e, &n).v0 * sign };
            o += &format!("{} {} {} {:.4} {:.4} {:.4} {} {} {}\n", g.id, see as u8, s.fighters[x].cd_dash, net.eval(&e, s).v0 * sign, with(0), with(e.rules.dash_cooldown), g.z as f32 * sign,
                lead(r.tick + 10) - lead(r.tick), lead(r.tick + 20) - lead(r.tick));
        }
        lines.lock().unwrap().push(o);
    }); });
    let mut out = std::io::BufWriter::new(std::fs::File::create(&a[3]).unwrap());
    for l in lines.into_inner().unwrap() { out.write_all(l.as_bytes()).unwrap(); }
}
