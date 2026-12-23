//! singles LIST [SECS]: what the best answer to one single move of ours costs over the next 3 ticks, for the move played and for the move where it
//! costs least. LIST: group, replay, tick, our seat, the move played.

use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use victris_engine::replay::parse_replay;
use victris_engine::searcher::go_name;
use victris_engine::Engine;
use victris_exact::{Ask, Exact};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let secs = args.get(1).map_or(4.0, |s| s.parse().unwrap());
    let e = Engine::shipped("columns-21");
    let list = std::fs::read_to_string(&args[0]).unwrap();
    let (lines, next): (Vec<&str>, _) = (list.lines().collect(), AtomicUsize::new(0));
    println!("group\tgame\ttick\tmoves\tasked\tplayed\tworth\tgives\tworst\tleast\tsafest");
    std::thread::scope(|sc| {
        for _ in 0..4 {
            sc.spawn(|| {
                let exact = Exact::new(&e);
                while let Some(line) = lines.get(next.fetch_add(1, Relaxed)) {
                    let f: Vec<&str> = line.split('\t').collect();
                    let (tick, us): (i32, usize) = (f[2].parse().unwrap(), f[3].parse().unwrap());
                    let r = parse_replay(&std::fs::read_to_string(f[1]).unwrap()).unwrap();
                    let mut s = r.engine.new_match(r.seed);
                    for t in &r.ticks {
                        if s.tick >= tick || s.result.is_some() {
                            break;
                        }
                        e.step(&mut s, &t.turns);
                    }
                    let Some(a) = exact.ask(&s, us, &Ask { ticks: 3, worst: true, secs, ..Default::default() }) else { continue };
                    let goes: Vec<_> = a.goes.iter().enumerate().filter_map(|(g, r)| Some((g, (*r)?))).collect();
                    let worst: Vec<(f32, usize)> = goes.iter().filter_map(|(g, r)| Some((r.worst?.0, *g))).collect();
                    let Some((_, p)) = goes.iter().find(|g| go_name(g.0) == f[4]) else { continue };
                    let (Some(w), Some(low)) = (p.worst, worst.iter().min_by(|a, b| a.0.total_cmp(&b.0))) else { continue };
                    println!("{}\t{}\t{tick}\t{}\t{}\t{}\t{:.2}\t{:.2}\t{:.2}\t{:.2}\t{}", f[0], f[1].rsplit('/').next().unwrap(), goes.len(), worst.len(), f[4], a.worth, p.gives, w.0, low.0, go_name(low.1));
                }
            });
        }
    });
}
