//! unmasked MAP NET.json FILES.own...: the kinds of turn that were on the search's list, got no share (under 1 in 510), and are left out by the teaching (`owntrain` takes the kinds with a share and those of `pvnet::turns`): how much
//! of the network's own shares lies on them, in sight and out of sight, and on the most of them.
use victris_engine::ownlog::{Game, STORED};
use victris_engine::observe::can_see;
use victris_engine::pvnet::{class_of, encode, turns, Inputs, Pass, PvNet, CLASSES};
use victris_engine::Engine;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&a[0]);
    let net = PvNet::load(std::path::Path::new(&a[1])).unwrap();
    let (mut x, mut p, mut list) = (Inputs::default(), Pass::default(), Vec::new());
    let mut n = [[0f64; 6]; 2];
    let mut by = [[0f64; 4]; 2];
    for f in &a[2..] {
        for g in Game::read_all(&std::fs::read(f).unwrap()) {
            for r in &g.recs {
                let all: u32 = r.pol.iter().map(|v| *v as u32).sum();
                if all == 0 || r.kind == STORED { continue; }
                let me = r.me as usize;
                let d = !can_see(&e.rules, &e.map, r.s.fighters[0].pos, r.s.fighters[1].pos) as usize;
                encode(&e, &r.s, me, &mut x);
                net.forward(&x, &mut p);
                turns(&e, &r.s, me, &mut list);
                let mut now: [bool; CLASSES] = std::array::from_fn(|c| r.pol[c] > 0);
                list.iter().for_each(|t| now[class_of(t)] = true);
                let on = |c: usize| r.offer[c] || now[c];
                let top = (0..CLASSES).filter(|c| on(*c)).map(|c| p.logits[c]).fold(f32::MIN, f32::max);
                let sum: f32 = (0..CLASSES).filter(|c| on(*c)).map(|c| (p.logits[c] - top).exp()).sum();
                let lost: f32 = (0..CLASSES).filter(|c| r.offer[*c] && !now[*c]).map(|c| (p.logits[c] - top).exp()).sum::<f32>() / sum;
                for c in (0..CLASSES).filter(|c| r.offer[*c] && !now[*c]) { by[d][c % 4] += ((p.logits[c] - top).exp() / sum) as f64; }
                let c = &mut n[d];
                c[0] += 1.0; c[1] += lost as f64; c[2] += (lost > 0.1) as u8 as f64; c[3] += (0..CLASSES).filter(|c| r.offer[*c]).count() as f64; c[4] += (0..CLASSES).filter(|c| r.offer[*c] && !now[*c]).count() as f64;
                c[5] += (0..CLASSES).filter(|c| r.offer[*c] && now[*c] && r.pol[*c] == 0).map(|c| ((p.logits[c] - top).exp() / sum) as f64).sum::<f64>();
            }
        }
    }
    for (k, c) in ["in sight", "out of sight"].iter().zip(n) { println!("{} {k}: {} lessons, {:.1} kinds on offer, {:.1} of them left out by the teaching; {:.2}% of the network's shares on those (over 10% in {:.1}% of the lessons); on kinds without a share that the teaching does push down: {:.2}%", a[0], c[0], c[3] / c[0], c[4] / c[0], 100.0 * c[1] / c[0], 100.0 * c[2] / c[0], 100.0 * c[5] / c[0]); }
    println!("   out of sight by attack (none, frost, gun, repulsor): {:.2?}%", by[1].map(|v| 100.0 * v / n[1][0]));
}
