//! ownsetups MAP SETUPS OUT NETS DIR...: does the network's value know what a winning setup is worth? One line for each turn in sight of the
//! lesson games: the hp of the setup that is on for this side and of the one for the other (0: none), the hp lead now and 20 ticks on, the
//! result, and the value of each network (NETS: files with commas between), this side's.
use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use victris_engine::observe::can_see;
use victris_engine::ownlog::Game;
use victris_engine::pvnet::PvNet;
use victris_engine::setupbook::Book;
use victris_engine::Engine;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let (book, refused) = Book::read(&e, &std::fs::read_to_string(&a[1]).unwrap());
    eprintln!("{} setups, {} lines not used {:?}", book.lines, refused.len(), refused.first());
    let nets: Vec<PvNet> = a[3].split(',').map(|f| PvNet::load(std::path::Path::new(f)).unwrap()).collect();
    let mut out = std::io::BufWriter::new(std::fs::File::create(&a[2]).unwrap());
    writeln!(out, "game me tick gain ogain lead d20 z {}", (0..nets.len()).map(|i| format!("v{i}")).collect::<Vec<_>>().join(" ")).unwrap();
    let mut games: Vec<Game> = a[4..].iter().flat_map(|d| std::fs::read_dir(d).unwrap().flatten().map(|f| f.path())).filter(|f| f.extension().is_some_and(|x| x == "own"))
        .flat_map(|f| Game::read_all(&std::fs::read(f).unwrap())).collect();
    games.iter_mut().for_each(|g| g.with_since(&e));
    let (next, lines) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    std::thread::scope(|sc| for _ in 0..2 { sc.spawn(|| loop {
        let Some(g) = games.get(next.fetch_add(1, Relaxed)) else { break };
        // each side's own hp by tick, as that side knows it
        let hp: HashMap<(i32, usize), i32> = g.recs.iter().map(|r| ((r.tick, r.me as usize), r.s.fighters[r.me as usize].hp)).collect();
        let last = g.recs.iter().map(|r| r.tick).max().unwrap_or(0);
        let at = |t: i32, x: usize| {
            if t > last && (g.z as i32) * (if x == 0 { 1 } else { -1 }) < 0 { return 0; }
            (0..60).find_map(|k| hp.get(&(t.min(last) - k, x)).copied()).unwrap_or(0)
        };
        let mut o = String::new();
        for r in &g.recs {
            let (x, s) = (r.me as usize, &r.s);
            if !can_see(&e.rules, &e.map, s.fighters[0].pos, s.fighters[1].pos) || !(r.kind == 1 || r.kind == 3) { continue; }
            let on = |i: usize| book.on(s, i).map_or(0.0, |t| t.entry.net);
            let sign = if x == 0 { 1.0 } else { -1.0 };
            let lead = |t: i32| at(t, x) - at(t, 1 - x);
            let now = s.fighters[x].hp - s.fighters[1 - x].hp;
            o += &format!("{} {x} {} {:.2} {:.2} {now} {} {}", g.id, r.tick, on(x), on(1 - x), lead(r.tick + 20) - now, g.z as f32 * sign);
            for n in &nets { o += &format!(" {:.4}", n.eval(&e, s).v0 * sign); }
            o.push('\n');
        }
        lines.lock().unwrap().push(o);
    }); });
    for l in lines.into_inner().unwrap() { out.write_all(l.as_bytes()).unwrap(); }
}
