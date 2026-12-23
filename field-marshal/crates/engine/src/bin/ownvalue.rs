//! ownvalue MAP OUT NETS FILES.own...: the value of each network (NETS: files with commas between) in every turn of games, as the side to move
//! believed the position, beside the result: is the value right against this kind of opponent? FILE is the number of the file.
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::ownlog::Game;
use victris_engine::pvnet::PvNet;
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let nets: Vec<PvNet> = a[2].split(',').map(|f| PvNet::load(std::path::Path::new(f)).unwrap()).collect();
    let mut out = std::io::BufWriter::new(std::fs::File::create(&a[1]).unwrap());
    writeln!(out, "file game me tick kind lead z q {}", (0..nets.len()).map(|i| format!("v{i}")).collect::<Vec<_>>().join(" ")).unwrap();
    let mut games: Vec<(usize, Game)> = a[3..].iter().enumerate().flat_map(|(i, f)| Game::read_all(&std::fs::read(f).unwrap()).into_iter().map(move |g| (i, g))).collect();
    games.iter_mut().for_each(|g| g.1.with_since(&e));
    let (next, lines) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|sc| for _ in 0..2 { sc.spawn(|| loop {
        let Some((file, g)) = games.get(next.fetch_add(1, Relaxed)) else { break };
        let mut o = String::new();
        for r in g.recs.iter().filter(|r| r.kind != 0) {
            let (x, s) = (r.me as usize, &r.s);
            let sign = if x == 0 { 1.0 } else { -1.0 };
            o += &format!("{file} {} {x} {} {} {} {} {:.4}", g.id, r.tick, r.kind, s.fighters[x].hp - s.fighters[1 - x].hp, g.z as f32 * sign, r.q.map_or(9.0, |q| q * sign));
            for n in &nets { o += &format!(" {:.4}", n.eval(&e, s).v0 * sign); }
            o.push('\n');
        }
        lines.lock().unwrap().push(o);
    }); });
    for l in lines.into_inner().unwrap() { out.write_all(l.as_bytes()).unwrap(); }
}
