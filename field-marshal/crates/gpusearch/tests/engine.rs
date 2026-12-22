//! As `metal.rs`, with every batch's network on the Neural Engine, and with every second one's. Needs the
//! networks and their Core ML models: GPUSEARCH_NETS a folder of MAP.json, GPUSEARCH_ENGINE a folder of
//! MAP.tail.vN.mlmodelc (`tail`: what comes after the first layer; or MAP.whole.vN, with ENGINE_WHOLE=1).

#![cfg(gpusearch)]

use victris_engine::pvnet::{Inputs, Pass, PvNet, CLASSES};
use victris_engine::pvsearch::PvConfig;
use victris_engine::{Engine, RawTurn};
use victris_gpusearch::flow::{Chip, Flow, FlowHow};
use victris_gpusearch::tree::{adds_up, list, NONE};
use victris_gpusearch::{cpu, Tables, CAPIN, LISTS, OUT};

#[test]
fn the_neural_engine_reads_positions_as_the_processor_does() {
    use victris_gpusearch::gpu::{ane::EngineHow, Metal};
    let (Ok(dir), Ok(models)) = (std::env::var("GPUSEARCH_NETS"), std::env::var("GPUSEARCH_ENGINE")) else {
        return println!("nothing to check: GPUSEARCH_NETS and GPUSEARCH_ENGINE are not set");
    };
    let whole = std::env::var("ENGINE_WHOLE").is_ok();
    let kind = if whole { "whole" } else { "tail" };
    let maps: Vec<&str> = ["arena-21", "columns-21", "pillars-21"].into_iter().filter(|m| std::path::Path::new(&format!("{models}/{m}.{kind}.v512.mlmodelc")).exists()).collect();
    assert!(!maps.is_empty(), "no models in {models}");
    let nets: Vec<PvNet> = maps.iter().map(|m| PvNet::load(std::path::Path::new(&format!("{dir}/{m}.json"))).unwrap().widened()).collect();
    let engines: Vec<Engine> = maps.iter().map(|m| Engine::shipped(m)).collect();
    let how = FlowHow::with_room(40_000);
    let mut chip = Metal::open((0..maps.len()).map(|m| (&nets[m], Tables::new(&engines[m], true).unwrap())).collect(), &how, 512, std::env::var_os("GPUSEARCH_SIDE").is_some()).unwrap();
    for (m, map) in maps.iter().enumerate() {
        chip.engine(m, &EngineHow { path: &format!("{models}/{map}.{kind}"), views: &[512, 1024], whole, threads: 2, spin: 0.0 }).unwrap();
    }
    let mut f = Flow::new(chip, &how);
    let (mut x, mut p) = (Inputs::default(), Pass::default());
    for m in 0..maps.len() {
        let (e, net) = (&engines[m], &nets[m]);
        let mut check = Tables::new(e, true).unwrap();
        // (from the start of a match, and from ticks on, where its own search has led it)
        let mut s = e.new_match(5);
        let (mut looked, mut ends, mut worst) = (0, 0, [0f32; 2]);
        for turn in 0..6 {
            let cfg = PvConfig { corner: [2, 1], blind: [true, false], ..PvConfig::default() };
            f.chip.turn_to(m);
            f.chip.engine_share(0, 1);
            f.plant(m, &s, &cfg).unwrap();
            f.chip.engine_share(1, 1 + turn as u32 % 2);
            f.run(12_000, None, 2 + turn % 2, None).unwrap();
            check.pack(&s).unwrap();
            let (told, n, waiting) = f.told();
            assert!(told.bad == 0 && waiting == 0);
            let (did, _) = f.chip.engine_did();
            // (the root's own batch went before `engine_share`)
            let of = f.batches as usize - 1;
            assert_eq!(did, if turn % 2 == 0 { of } else { of.div_ceil(2) }, "batches that went to the Neural Engine, of {of}");
            let best = f.root().map(|l| l.iter().max_by_key(|a| a.1).map_or(RawTurn::IDLE, |a| a.0));
            let aims = *f.chip.aims();
            let (nodes, pos, acts, _) = f.chip.tree();
            adds_up(&nodes[..n], acts, 0).unwrap();
            for i in (0..n).step_by(5) {
                let d = &nodes[i];
                looked += 1;
                if d.parent != NONE {
                    let up = &nodes[d.parent as usize];
                    let codes = [list(up, acts, 0)[(d.pair >> 16) as usize].code, list(up, acts, 1)[(d.pair & 0xffff) as usize].code];
                    assert_eq!(cpu::step(&check, &[pos[d.parent as usize]], &[codes])[0], pos[i], "{} position {i}: the turns {codes:?} played", maps[m]);
                }
                assert_eq!(d.result, pos[i].result as u32);
                if d.result != 0 {
                    ends += 1;
                    continue;
                }
                let (idx, val, cnt) = cpu::encode(&check, &[pos[i]]);
                let mut out = vec![0f32; 2 * OUT];
                for v in 0..2 {
                    let k = cnt[v] as usize;
                    (x.n, x.n0, x.n1) = (k, k, k);
                    x.idx[..k].copy_from_slice(&idx[v * CAPIN..][..k]);
                    x.val[..k].copy_from_slice(&val[v * CAPIN..][..k]);
                    net.forward(&x, &mut p);
                    out[v * OUT] = p.g;
                    out[v * OUT + 1..][..CLASSES].copy_from_slice(&p.logits);
                }
                // half floats on the GPU, whole ones here
                worst[0] = worst[0].max((((out[0] - out[OUT]) * 0.5).tanh() - d.v).abs());
                if i == 0 {
                    continue; // (the root's shares are made more even)
                }
                let (codes, priors, len) = cpu::lists(&check, &[pos[i]], &aims, &out, how.even);
                for v in 0..2 {
                    let mut want: Vec<_> = (v * LISTS..v * LISTS + len[v] as usize).map(|k| (codes[k], priors[k])).collect();
                    let mut have: Vec<_> = list(d, acts, v).iter().map(|a| (a.code, a.prior)).collect();
                    assert!(have.windows(2).all(|w| w[0].1 >= w[1].1), "{} position {i}: the list is not in order", maps[m]);
                    want.sort_by_key(|t| t.0);
                    have.sort_by_key(|t| t.0);
                    assert!(want.iter().map(|t| t.0).eq(have.iter().map(|t| t.0)), "{} position {i}: other turns for fighter {v}", maps[m]);
                    worst[1] = want.iter().zip(&have).map(|(a, b)| (a.1 - b.1).abs()).fold(worst[1], f32::max);
                }
            }
            for _ in 0..12 {
                if s.result.is_none() {
                    e.step(&mut s, &best);
                }
            }
            if s.result.is_some() {
                s = e.new_match(looked as i64);
            }
        }
        println!("{}: {looked} positions as the processor has them, {ends} of them the end of a game; values off by at most {:.4}, shares by {:.4}", maps[m], worst[0], worst[1]);
        assert!(worst[0] < 0.01 && worst[1] < 0.01, "{}: values off by up to {}, shares by {}", maps[m], worst[0], worst[1]);
    }
}
