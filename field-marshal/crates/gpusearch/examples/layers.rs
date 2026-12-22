//! Other ways to do the network's first and second layer and the lists of turns (`tries.metal`) against the ones in use,
//! on positions of a real search: microseconds of the GPU, and how far the answers are apart.
//!   layers NETS_FOLDER [MAP] [SIZES] [ROUNDS]
//! About 20 seconds. The GPU is best otherwise idle.

#[cfg(not(gpusearch))]
fn main() {
    println!("this needs a Mac with Metal 4");
}

#[cfg(gpusearch)]
fn main() {
    // (these leave something out: they only show what the parts of a step take)
    const PARTS_ONLY: [&str; 2] = ["learn_turns", "learn_shares"];
    use std::time::{Duration, Instant};
    use victris_engine::pvnet::PvNet;
    use victris_engine::pvsearch::PvConfig;
    use victris_engine::{Engine, RawTurn};
    use victris_gpusearch::flow::{Chip, Flow, FlowHow, GAsk, SLOTS};
    use victris_gpusearch::gpu::{Metal, TRIES};
    use victris_gpusearch::tree::list;
    use victris_gpusearch::Tables;

    let a: Vec<String> = std::env::args().skip(1).collect();
    let map = a.get(1).map_or("arena-21", |m| m.as_str());
    let net = PvNet::load(std::path::Path::new(&format!("{}/{map}.json", a[0]))).expect("the map's network").widened();
    let e = Engine::shipped(map);
    let how = FlowHow::with_room(400_000);
    let mut f = Flow::new(Metal::open(vec![(&net, Tables::new(&e, true).unwrap())], &how, 2048).unwrap(), &how);
    // positions from the middle of a game's search
    let mut s = e.new_match(3);
    for _ in 0..40 {
        f.plant(0, &s, &PvConfig::default()).unwrap();
        f.run(3000, None, 2, None).unwrap();
        let best = f.root().map(|l| l.iter().max_by_key(|a| a.1).map_or(RawTurn::IDLE, |a| a.0));
        e.step(&mut s, &best);
        if s.result.is_some() {
            s = e.new_match(4);
        }
    }
    f.plant(0, &s, &PvConfig::default()).unwrap();
    f.run(60_000, None, 2, None).unwrap();
    let held = f.told().1;
    let chip = &mut *f.chip;
    let size = chip.batch();
    let asks: Vec<GAsk> = {
        let (nodes, _, acts, _) = chip.tree();
        (0..size).map(|i| 1 + i * (held - 1) / size).map(|i| {
            let (d, up) = (&nodes[i], &nodes[nodes[i].parent as usize]);
            GAsk { id: i as u32, from: d.parent, code: [list(up, acts, 0)[(d.pair >> 16) as usize].code, list(up, acts, 1)[(d.pair & 0xffff) as usize].code] }
        }).collect()
    };
    for slot in 0..SLOTS {
        chip.asks(slot)[..size].copy_from_slice(&asks);
    }
    println!("{map}, network {}x{}, positions of a search of {held}", net.h1, net.h2);

    let sizes: Vec<usize> = a.get(2).map_or("256,512,1024", |s| s.as_str()).split(',').map(|n| n.parse().unwrap()).collect();
    let rounds: usize = a.get(3).map_or(12, |n| n.parse().unwrap());
    // (from here on lists are written past the tree's, which is not used any more)
    // (its name, and the views a group does)
    let name = |t: usize| format!("{}, {} a group", TRIES[t].0, TRIES[t].2[0]);
    let answers = |chip: &mut Metal| -> (Vec<f32>, Vec<Vec<(u32, f32)>>) {
        // (first the same positions the other way round, with the steps in use: what a way leaves undone then shows)
        let way = std::mem::take(&mut chip.tries);
        chip.asks(0)[..size].reverse();
        chip.clear();
        chip.time(0..6, size, 1).unwrap();
        chip.asks(0)[..size].reverse();
        chip.tree().2.iter_mut().for_each(|a| (a.code, a.prior) = (0, 0.0));
        chip.tries = way;
        chip.clear();
        chip.time(0..6, size, 1).unwrap();
        let got = chip.answers(0).1[..size].to_vec();
        let acts = chip.tree().2;
        let lists = got.iter().flat_map(|g| [0, 1].map(|x| {
            // (in the order they stand in: the largest share first)
            acts[g.acts[x] as usize..][..g.len[x] as usize].iter().map(|a| (a.code, a.prior)).collect::<Vec<_>>()
        })).collect();
        (got.iter().map(|g| g.v).collect(), lists)
    };
    let base = answers(chip);
    let ways: Vec<Vec<usize>> = std::iter::once(vec![]).chain((0..TRIES.len()).map(|t| vec![t])).collect();
    let (least, most) = base.0.iter().fold((1f32, -1f32), |m, v| (m.0.min(*v), m.1.max(*v)));
    println!("the values in use run from {least:.3} to {most:.3}; {} turns in the lists", base.1.iter().map(|l| l.len()).sum::<usize>());
    println!("answers of {size} positions against the ones in use: the values, the turns, their shares");
    for w in &ways[1..] {
        chip.tries = w.clone();
        let other = answers(chip);
        let v = base.0.iter().zip(&other.0).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
        let same = base.1.iter().zip(&other.1).filter(|(a, b)| a.iter().map(|t| t.0).eq(b.iter().map(|t| t.0))).count();
        let p = base.1.iter().zip(&other.1).flat_map(|(a, b)| a.iter().zip(b).map(|(a, b)| (a.1 - b.1).abs())).fold(0f32, f32::max);
        println!("  {:24} values off by at most {v:.1e}, {same} of {} lists with the same turns in the same order, shares off by at most {p:.1e}", name(w[0]), 2 * size);
    }
    let t0 = Instant::now();
    chip.tries.clear();
    while t0.elapsed() < Duration::from_millis(500) {
        chip.clear();
        chip.time(0..6, 512, 8).unwrap();
    }
    println!("microseconds of the GPU for the one step, the best and the middle of {rounds} rounds, each way once a round");
    for &n in &sizes {
        let times = (8192 / n).clamp(4, 32);
        // the present way of each layer, and the others
        let list: Vec<(String, usize, Vec<usize>)> = [("first, in use".to_string(), 2, vec![]), ("second, in use".to_string(), 3, vec![]), ("lists, in use".to_string(), 5, vec![]), ("game step".to_string(), 0, vec![]), ("inputs".to_string(), 1, vec![]), ("last layer".to_string(), 4, vec![])].into_iter().chain(TRIES.iter().enumerate().map(|(t, k)| (name(t), k.1, vec![t]))).collect();
        let mut took = vec![Vec::new(); list.len()];
        for _ in 0..rounds {
            for (k, (_, step, w)) in list.iter().enumerate() {
                chip.tries = w.clone();
                if *step == 5 {
                    chip.clear();
                }
                took[k].push(chip.time(*step..step + 1, n, times).unwrap() / times as f64 * 1e6);
            }
        }
        println!("  {n} positions:");
        for ((name, _, _), t) in list.iter().zip(&mut took) {
            t.sort_by(f64::total_cmp);
            println!("    {name:24} {:6.1} {:6.1}", t[0], t[t.len() / 2]);
        }
        // a whole batch with the quickest of each layer
        let best = |step: usize| (0..list.len()).filter(|k| list[*k].1 == step && !list[*k].2.iter().any(|t| PARTS_ONLY.contains(&TRIES[*t].0))).min_by(|a, b| took[*a][rounds / 2].total_cmp(&took[*b][rounds / 2])).unwrap();
        let quick: Vec<usize> = [best(2), best(3), best(5)].iter().flat_map(|k| list[*k].2.clone()).collect();
        let mut whole = [Vec::new(), Vec::new()];
        for _ in 0..rounds {
            for (k, w) in [vec![], quick.clone()].into_iter().enumerate() {
                chip.tries = w;
                chip.clear();
                whole[k].push(chip.time(0..6, n, times).unwrap() / times as f64 * 1e6);
            }
        }
        whole.iter_mut().for_each(|t| t.sort_by(f64::total_cmp));
        println!("    all six steps            {:6.1} {:6.1}; with {}: {:6.1} {:6.1}", whole[0][0], whole[0][rounds / 2], quick.iter().map(|t| name(*t)).collect::<Vec<_>>().join(" and "), whole[1][0], whole[1][rounds / 2]);
    }
}
