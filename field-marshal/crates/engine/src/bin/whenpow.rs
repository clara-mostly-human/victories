//! whenpow MAP NET,NET,.. SHARE FILE.own ...: how well networks foretell the end of games held out (a SHARE of them by number, as owntrain holds them out), over all turns and where one side alone has a
//! power-up: the loss against the result, what they say for that side, and how it really ended for it.
use victris_engine::ownlog::Game;
use victris_engine::pvnet::{loss_grad, PvNet, Sample, Scratch};
use victris_engine::pvsearch::Rng;
use victris_engine::Engine;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let nets: Vec<PvNet> = a[1].split(',').map(|p| { let mut n = PvNet::load(std::path::Path::new(p)).unwrap().widened(); n.one_ages(); n }).collect();
    let share: f64 = a[2].parse().unwrap();
    let mut held: Vec<(usize, Sample, Option<bool>, i32)> = Vec::new();
    let mut games = 0;
    for f in &a[3..] {
        for mut g in Game::read_all(&std::fs::read(f).unwrap()) {
            let mut h = Rng::new(g.id ^ 0x5bd1);
            if h.unit() >= share { continue }
            games += 1;
            g.with_since(&e);
            for r in g.recs.iter().step_by(3) {
                let s = r.sample(g.z);
                let on = [0, 1].map(|i| s.s.fighters[i].power_until > s.s.tick);
                let (alone, left) = match on { [true, false] => (Some(true), s.s.fighters[0].power_until - s.s.tick), [false, true] => (Some(false), s.s.fighters[1].power_until - s.s.tick), _ => (None, 0) };
                held.push((games, s, alone, left));
            }
        }
    }
    println!("{} games, {} turns", games, held.len());
    let (ne, te) = (&nets, &held);
    let out: Vec<Vec<f64>> = std::thread::scope(|sc| { let hs: Vec<_> = ne.iter().map(|n| { let e = &e; sc.spawn(move || { let mut sc = Scratch::default(); te.iter().map(|(_, s, _, _)| loss_grad(n, e, s, 0.0, 1.0, &mut sc, None).value as f64).collect::<Vec<f64>>() }) }).collect(); hs.into_iter().map(|h| h.join().unwrap()).collect() });
    for (name, keep) in [("all turns", 0), ("one side alone with a power-up", 1), ("of these, 25 ticks or more left", 2), ("of these, under 25", 3)] {
        let at: Vec<usize> = (0..held.len()).filter(|i| match keep { 0 => true, 1 => held[*i].2.is_some(), 2 => held[*i].2.is_some() && held[*i].3 >= 25, _ => held[*i].2.is_some() && held[*i].3 < 25 }).collect();
        println!("{name}: {} turns", at.len());
        for (k, p) in a[1].split(',').enumerate() {
            let l = at.iter().map(|i| out[k][*i]).sum::<f64>() / at.len() as f64;
            // against the first network, games as wholes
            let mut by = vec![0.0; games + 1];
            let m = at.iter().map(|i| out[k][*i] - out[0][*i]).sum::<f64>() / at.len() as f64;
            at.iter().for_each(|i| by[held[*i].0] += out[k][*i] - out[0][*i] - m);
            let sd = by.iter().map(|x| x * x).sum::<f64>().sqrt() / at.len() as f64;
            println!("   {:32} loss {l:.4}, against the first {m:+.4} +-{:.4}", p.rsplit('/').next().unwrap(), 1.96 * sd);
        }
    }
}
