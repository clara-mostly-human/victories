//! owndiff A.own.. -- B.own..: games with the same number, record by record: where the first difference is, and in what.
use victris_engine::ownlog::Game;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let cut = a.iter().position(|x| x == "--").unwrap();
    let heap = |l: &[String]| -> std::collections::BTreeMap<u64, Game> { l.iter().flat_map(|f| Game::read_all(&std::fs::read(f).unwrap())).map(|g| (g.id, g)).collect() };
    let (x, y) = (heap(&a[..cut]), heap(&a[cut + 1..]));
    for (id, g) in &x {
        let Some(h) = y.get(id) else { continue };
        let what = |i: usize| -> Vec<&str> {
            let (p, q) = (&g.recs[i], &h.recs[i]);
            let mut o = vec![];
            if (p.tick, p.me) != (q.tick, q.me) { o.push("tick or side") }
            if p.kind != q.kind { o.push("kind") }
            if p.last_seen != q.last_seen { o.push("last seen") }
            if p.q != q.q { o.push("value") }
            if p.pol != q.pol { o.push("shares") }
            if p.offer != q.offer { o.push("offer") }
            if format!("{:?}", p.s) != format!("{:?}", q.s) { o.push("position") }
            o
        };
        let n = g.recs.len().min(h.recs.len());
        match (0..n).find(|i| !what(*i).is_empty()) {
            None => println!("{id}: {} and {} records, all the same", g.recs.len(), h.recs.len()),
            Some(i) => println!("{id}: {} and {} records, first other at tick {} side {} kind {}: {:?}", g.recs.len(), h.recs.len(), g.recs[i].tick, g.recs[i].me, g.recs[i].kind, what(i)),
        }
    }
}
