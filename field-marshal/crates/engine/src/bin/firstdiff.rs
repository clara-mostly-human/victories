//! firstdiff A.own B.own: where the same games of two runs (by number) first differ: the tick, whose sight, and what differs (its position, its value, its shares, its list).
use victris_engine::ownlog::Game;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let [x, y] = [&a[0], &a[1]].map(|f| Game::read_all(&std::fs::read(f).unwrap()));
    let mut same = 0;
    for g in &x {
        let Some(h) = y.iter().find(|h| h.id == g.id) else { continue };
        let at = g.recs.iter().zip(&h.recs).position(|(a, b)| a.tick != b.tick || a.me != b.me || a.kind != b.kind || a.q != b.q || a.pol != b.pol || a.offer != b.offer || a.s != b.s);
        let Some(i) = at.or((g.recs.len() != h.recs.len()).then(|| g.recs.len().min(h.recs.len()))) else { same += 1; continue };
        let (Some(a), Some(b)) = (g.recs.get(i), h.recs.get(i)) else { println!("game {}: one is shorter, {} and {} records", g.id, g.recs.len(), h.recs.len()); continue };
        println!("game {}: record {i} of {}: tick {} {}, fighter {} {}, kind {} {}, position {}, value {:?} {:?}, lists {}, shares {} apart; hp {:?} {:?}, turns before {:?}", g.id, g.recs.len(), a.tick, b.tick, a.me, b.me, a.kind, b.kind,
            if a.s == b.s { "the same" } else { "DIFFERENT" }, a.q, b.q, if a.offer == b.offer { "the same" } else { "DIFFERENT" },
            a.pol.iter().zip(&b.pol).map(|(p, q)| p.abs_diff(*q) as u32).sum::<u32>() as f32 / 510.0, a.s.fighters.map(|f| f.hp), b.s.fighters.map(|f| f.hp), a.last_seen);
    }
    println!("{same} of {} games are the same", x.len());
}
