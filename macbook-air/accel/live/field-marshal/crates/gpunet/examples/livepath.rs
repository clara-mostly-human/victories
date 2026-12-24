//! A move as the live bot makes it: the tree kept from the last tick, thinking between turns, then the search until the
//! time is up. Where does the time go? livepath MAP NET MS TICKS FLIGHT:NODES:KEEP(0|1):PONDER_MS...
use std::time::{Duration, Instant};
use victris_engine::{pvnet::PvNet, pvsearch::{Batching, PvConfig, Search}, Engine};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let net = PvNet::load(std::path::Path::new(&a[2])).unwrap();
    let e = Engine::shipped(&a[1]);
    let (ms, ticks): (u64, usize) = (a[3].parse().unwrap(), a[4].parse().unwrap());
    let g = victris_gpunet::GpuNet::open(&net, 10).unwrap();
    for set in &a[5..] {
        let v: Vec<u64> = set.split(':').map(|x| x.parse().unwrap()).collect();
        let how = Batching { flight: v[0] as usize, least: v[0] as usize / 4, loss: 0.0, grace: Duration::ZERO, ..Default::default() };
        let cfg = || PvConfig { max_nodes: v[1] as usize, ..Default::default() };
        let mut s = e.new_match(3);
        let mut warm = Search::new(&e, &net, PvConfig::default());
        for _ in 0..24 { warm.iterate(&s, 200); let p = [warm.best(0), warm.best(1)]; e.step(&mut s, &p); warm.clear(); }
        let mut kept = None;
        let (mut lines, mut carried, mut before, mut inside, mut rows, mut after) = (0u64, 0u64, 0.0f64, 0.0f64, Vec::new(), 0.0f64);
        let mut n = 0;
        while n < ticks && s.result.is_none() {
            while !g.rested() { std::thread::sleep(Duration::from_micros(50)); }
            let t = Instant::now();
            let mut se = Search::new(&e, &net, cfg());
            let mut had = 0;
            if let Some((tree, root)) = kept.take() {
                se.start_from(tree);
                if se.advance_to(&root, &s) { had = se.visits(); }
            }
            let t1 = t.elapsed().as_secs_f64() * 1e3;
            let r = se.iterate_batched(&s, u32::MAX, 1, Some(t + Duration::from_millis(ms)), &g, how);
            let t2 = t.elapsed().as_secs_f64() * 1e3;
            let nodes = se.nodes();
            let pair = [se.best(0), se.best(1)];
            if v[3] > 0 {
                while !g.rested() { std::thread::sleep(Duration::from_micros(50)); }
                se.ponder_batched(&s, 0, &pair[0], u32::MAX, 1, Some(Instant::now() + Duration::from_millis(v[3])), &g, Batching { grace: Duration::from_millis(10), ..how });
            }
            let t3 = Instant::now();
            if v[2] == 1 { kept = Some((se.into_tree(), s)); } else { drop(se); }
            after += t3.elapsed().as_secs_f64() * 1e3;
            e.step(&mut s, &pair);
            if n > 0 { lines += r.lines as u64; carried += had as u64; before += t1; inside += t2 - t1; rows.push(nodes); }
            n += 1;
        }
        let k = (n - 1) as f64;
        println!("{set:>20}: {:>4.0}k fresh lines a move, {:>4.0}k carried over; {:>5.1} ms before the search, {:>5.1} in it ({:.0}k lines/s), {:.1} after; {:.0}k positions at the end", lines as f64 / k / 1e3, carried as f64 / k / 1e3, before / k, inside / k, lines as f64 / inside, after / k, rows.iter().sum::<usize>() as f64 / k / 1e3);
    }
}
