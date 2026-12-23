//! Is the tree of the search in waves what the game and the network say? A game as the bot plays it (the shots ahead and round corners,
//! the tree kept from tick to tick), and after every move ways down the tree are played again with the engine itself and read by the
//! network on the processor (`Waves::audit`):
//!   audit MAP NET.json START MOVES LINES WAY [WALKS]
//! LINES: 700000, or a time such as 150ms. WAY: `w8192k2`, waves of so many lines at most and so many in a hand-over; `slow8192` the
//! same on this processor instead of the GPU. BOTH=1 in the environment: two waves at once. ROOM: positions the store has room for
//! (3000000), RING: boards whose numbers are kept, a power of two.
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{pick, PvConfig, Rng};
use victris_engine::state::FState;
use victris_engine::{Engine, RawTurn};
use victris_gpusearch::flow::Lead;
use victris_gpusearch::wave::{Sea, Slow, WaveHow, Waves};
use victris_gpusearch::Tables;

fn game<C: Sea>(mut w: Waves<C>, e: &Engine, net: &PvNet, a: &[String]) {
    let cfg = PvConfig { lead_at: 256, corner: [2, 2], ..PvConfig::default() };
    let (start, moves): (u64, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let walks: usize = a.get(6).map_or(400, |v| v.parse().unwrap());
    let (mut s, mut rng) = (e.new_match(9000 + start as i64), Rng::new(177 + start));
    let (mut on, mut made, mut sum) = (false, 0, [0f64; 5]);
    while s.result.is_none() && made < moves {
        let mut pair = [RawTurn::IDLE; 2];
        if (0..2).any(|x: usize| s.fighters[x].alive && s.fighters[x].state == FState::Idle) {
            made += 1;
            if !on { w.plant(0, &s, &cfg).unwrap(); }
            w.aim(&s, &cfg);
            let (kept, lead) = (w.visits(), Lead { e, cfg: &cfg, root: &s, net: None });
            let lines = match a[4].strip_suffix("ms") {
                Some(ms) => w.run(u32::MAX, Some(Instant::now() + Duration::from_millis(ms.parse().unwrap())), 2, Some(&lead)),
                None => w.run(a[4].parse().unwrap(), None, 2, Some(&lead)),
            }.expect("the GPU answers");
            w.quiet();
            let whole = w.adds_up();
            let r = w.audit(e, net, &cfg, &s, walks, &mut rng);
            let t = w.told();
            println!("tick {}: {kept} lines kept, {lines} new; {} positions looked at, {} with lists, {} over, down to {}; values {:+.5} {:.5} at most {:.4}, shares at most {:.4}; {} faults{}; again {}, stopped {}, capped {}, moved {}",
                s.tick, r.positions, r.lists, r.over, r.deep, r.off[0] / r.positions.max(1) as f64, r.off[1] / r.positions.max(1) as f64, r.off[2], r.share, r.faults, whole.err().map_or(String::new(), |v| format!(", and {v}")), t.again, t.stopped, t.capped, w.moved.0);
            for f in &r.first { println!("    {f}"); }
            for (s, v) in sum.iter_mut().zip([r.positions as f64, r.off[0], r.off[1], r.faults as f64, r.lists as f64]) { *s += v; }
            let root = w.root();
            pair = [0, 1].map(|x| pick(&root[x].iter().map(|t| (t.0, t.1)).collect::<Vec<_>>(), if s.tick < 12 { 1.0 } else { 0.0 }, &mut rng));
            on = true;
        }
        let old = s;
        e.step(&mut s, &pair);
        on = on && s.result.is_none() && w.advance_to(e, &old, &s, &cfg);
    }
    println!("{made} moves: {} positions held against the engine and the network, {} with lists: {} faults; values {:+.5} for fighter 0 on average, {:.5} off", sum[0], sum[4], sum[3], sum[1] / sum[0], sum[2] / sum[0]);
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let set = |k: &str, or: u32| std::env::var(k).map_or(or, |v| v.parse().expect("a number"));
    let (e, net) = (Engine::shipped(&a[0]), PvNet::load(std::path::Path::new(&a[1])).expect("the map's network"));
    let wide = net.widened();
    let how = WaveHow { both: set("BOTH", 0) != 0, ring: set("RING", 1 << 20), ..WaveHow::with_room(set("ROOM", 3_000_000)) };
    if let Some(width) = a[5].strip_prefix("slow") {
        let how = WaveHow { width: width.parse().unwrap(), ..how };
        return game(Waves::new(Slow::new(vec![(&wide, Tables::new(&e, true).unwrap())], &how), &how), &e, &net, &a);
    }
    #[cfg(gpusearch)]
    {
        let (width, several) = a[5][1..].split_once('k').unwrap_or((&a[5][1..], "1"));
        let how = WaveHow { width: width.parse().unwrap(), several: several.parse().unwrap(), ..how };
        game(Waves::new(victris_gpusearch::ocean::Ocean::open(vec![(&wide, Tables::new(&e, true).unwrap())], &how).expect("the GPU"), &how), &e, &net, &a);
    }
    #[cfg(not(gpusearch))]
    panic!("this needs the GPU of a Mac");
}
