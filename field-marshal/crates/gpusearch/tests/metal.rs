//! The kernels on the GPU against the same functions as C++ (which `kernels.rs` holds against the
//! engine), on every fifth position of searched trees: the turns played, the values, the lists of
//! turns. Says so and passes where there is no such GPU.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use victris_engine::pvnet::{Inputs, Pass, PvNet, CLASSES, IN_SOON};
use victris_engine::pvsearch::PvConfig;
use victris_engine::state::Since;
use victris_engine::{Engine, RawTurn};
use victris_gpusearch::flow::{first_shares, open, open_beside, Chip, Flow, FlowHow, Lost, SLOTS};
use victris_gpusearch::tree::{adds_up, adds_up_joined, list, once, NONE};
use victris_gpusearch::{cpu, Tables, CAPIN, LISTS, OUT};

/// While it is set no answer of the GPU counts.
static SILENT: AtomicBool = AtomicBool::new(false);

#[test]
fn the_gpu_works_positions_out_as_the_processor_does() {
    check(false, None);
    println!("two batches side by side:");
    check(true, None);
    // GPUSEARCH_MODELS: the folder of the Neural Engine's models of the same networks
    if let Ok(models) = std::env::var("GPUSEARCH_MODELS") {
        println!("the Neural Engine runs the network:");
        check(true, Some(models.as_ref()));
    }
}

/// Every answer has the shares that its lists of turns begin with, to the last digit but one: all that the core's loop reads of most lists.
#[test]
fn the_answers_have_the_first_shares() {
    let (e, how) = (Engine::shipped("columns-21"), FlowHow::with_room(20_000));
    let dir = std::env::var("GPUSEARCH_NETS").unwrap_or(format!("{}/../../models/pv", env!("CARGO_MANIFEST_DIR")));
    let net = PvNet::load(std::path::Path::new(&format!("{dir}/columns-21.json"))).unwrap().widened();
    static NEVER: AtomicBool = AtomicBool::new(false);
    let mut f = match open(vec![(&net, Tables::new(&e, true).unwrap())], &how, 256, false, &NEVER) {
        Ok(chip) => Flow::new(chip, &how),
        Err(why) => return println!("nothing to check on this machine: {why}"),
    };
    // (one tree on a new chip, so that every answer in its places is about a list that is still there)
    f.plant(0, &e.new_match(5), &PvConfig::default()).unwrap();
    f.run(6_000, None, 3, None).unwrap();
    let got: Vec<_> = (0..SLOTS).flat_map(|slot| f.chip.answers(slot).1.to_vec()).filter(|g| g.result == 0 && g.len[0] > 0).collect();
    let acts = f.chip.tree().2;
    for g in &got {
        for (a, b) in g.first.as_flattened().iter().zip(first_shares(g, acts).as_flattened()) { assert!(a.abs_diff(*b) <= 1, "{g:?}: {a:x} and {b:x}"); }
    }
    assert!(got.len() > 256, "{} answers", got.len());
}

fn check(side: bool, models: Option<&std::path::Path>) {
    let maps = ["arena-21", "columns-21", "pillars-21"];
    // GPUSEARCH_NETS: another folder of networks, the big ones say
    let dir = std::env::var("GPUSEARCH_NETS").unwrap_or(format!("{}/../../models/pv", env!("CARGO_MANIFEST_DIR")));
    let nets = maps.map(|m| PvNet::load(std::path::Path::new(&format!("{dir}/{m}.json"))).unwrap().widened());
    let engines = maps.map(Engine::shipped);
    // (few boards kept, so that they take each other's places all the time)
    let how = FlowHow { join: 1, known: 16_384, armed: 12, ..FlowHow::with_room(40_000) };
    let parts = (0..3).map(|m| (&nets[m], Tables::new(&engines[m], true).unwrap())).collect();
    let chip = match models {
        Some(models) => open_beside(parts, &how, 512, models, &SILENT),
        None => open(parts, &how, 512, side, &SILENT),
    };
    let mut f = match chip {
        Ok(chip) => Flow::new(chip, &how),
        Err(why) => return println!("nothing to check on this machine: {why}"),
    };
    let (mut x, mut p) = (Inputs::default(), Pass::default());
    for m in 0..3 {
        let (e, net) = (&engines[m], &nets[m]);
        let mut check = Tables::new(e, true).unwrap();
        // (from the start of a match, and from ticks on, where its own search has led it)
        let mut s = e.new_match(5);
        let (mut looked, mut ends, mut worst) = (0, 0, [0f32; 2]);
        // positions with those inputs, and the most that they change a value
        let (mut told_since, mut moved) = (0, 0f32);
        for turn in 0..6 {
            // (half of the searches begin with one fighter's knowledge, by turns, so the network is told how long ago it saw things)
            if turn % 2 == 1 {
                s.since = Since { other: s.tick as i16 - 7, ..Since::new(turn / 2 % 2) };
                s.since.pads[turn / 2] = s.tick as i16 - 23;
            } else {
                s.since = Since::NOBODY;
            }
            let cfg = PvConfig { corner: [3, 1], blind: [true, false], ..PvConfig::default() };
            f.joining(0);
            f.plant(m, &s, &cfg).unwrap();
            f.least = [0.0, 1.0][turn / 2 % 2];
            f.run(12_000, None, 2 + turn % 3, None).unwrap();
            check.pack(&s).unwrap();
            let (told, n, waiting) = f.told();
            assert!(told.bad == 0 && waiting == 0);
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
                let mut without = [0f32; 2];
                for v in 0..2 {
                    let k = cnt[v] as usize;
                    (x.n, x.n0, x.n1, x.n2) = (k, k, k, k);
                    x.idx[..k].copy_from_slice(&idx[v * CAPIN..][..k]);
                    x.val[..k].copy_from_slice(&val[v * CAPIN..][..k]);
                    net.forward(&x, &mut p);
                    out[v * OUT] = p.g;
                    out[v * OUT + 1..][..CLASSES].copy_from_slice(&p.logits);
                    without[v] = p.g;
                    let old = (0..k).filter(|i| (x.idx[*i] as usize) < IN_SOON).count();
                    if old < k {
                        // (those inputs come last)
                        assert!(x.idx[old..k].iter().all(|i| *i as usize >= IN_SOON));
                        (x.n, x.n0, x.n1, x.n2) = (old, old, old, old);
                        net.hidden(&x, &mut p);
                        without[v] = p.g;
                        told_since += v;
                    }
                }
                // half floats on the GPU, whole ones here
                worst[0] = worst[0].max((((out[0] - out[OUT]) * 0.5).tanh() - d.v).abs());
                moved = moved.max((((out[0] - out[OUT]) * 0.5).tanh() - ((without[0] - without[1]) * 0.5).tanh()).abs());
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
        let (spared, [runs, boards, ..]) = (f.chip.spared(), f.chip.engine_did());
        assert!(models.is_none() || (runs > 0.0 && boards > 10_000.0), "{}: the Neural Engine read {boards} boards in {runs} runs", maps[m]);
        println!("{}: {:.0}% of the boards were known to the network", maps[m], 100.0 * spared);
        assert!(spared > 0.02, "{}: next to no board skipped the network", maps[m]);
        println!("{}: {looked} positions as the processor has them, {ends} of them the end of a game; values off by at most {:.4}, shares by {:.4}", maps[m], worst[0], worst[1]);
        println!("{}: {told_since} of them with how long ago things were seen, which changes a value by up to {moved:.4}", maps[m]);
        assert_eq!(told_since > 0, net.reads_since());
        assert!(worst[0] < 0.01 && worst[1] < 0.01, "{}: values off by up to {}, shares by {}", maps[m], worst[0], worst[1]);
        // all ways to a position share it, by the names that the GPU gives them
        for join in [1, 2, 0] {
            f.joining(join);
            f.plant(m, &e.new_match(5), &PvConfig::default()).unwrap();
            f.run(12_000, None, 3, None).unwrap();
            let ((_, n, _), stayed) = (f.told(), f.stayed);
            let shares = !f.chip.early();
            let (nodes, pos, acts, _) = f.chip.tree();
            if join > 0 && shares {
                adds_up_joined(&nodes[..n], acts, 0).unwrap();
                println!("{}: {} of {n} positions were there before", maps[m], once(&nodes[..n], &pos[..n], 0, stayed).unwrap());
            }
        }
        // The GPU falls silent in the middle of a search, with batches out that it goes on working on:
        // the search says so, and is of use again once they have ended, with none of them in its tree.
        let (s, cfg) = (e.new_match(9), PvConfig::default());
        for _ in 0..3 {
            f.plant(m, &s, &cfg).unwrap();
            assert_eq!(f.run(3000, None, 3, None), Ok(3000));
            let (told, n, waiting) = f.told();
            assert!(told.bad == 0 && waiting == 0 && f.visits() == 3000);
            let (nodes, _, acts, _) = f.chip.tree();
            adds_up(&nodes[..n], acts, 0).unwrap();
            std::thread::scope(|t| {
                t.spawn(|| {
                    std::thread::sleep(Duration::from_millis(20));
                    SILENT.store(true, Relaxed);
                });
                assert_eq!(f.run(u32::MAX, Some(Instant::now() + Duration::from_secs(2)), 3, None), Err(Lost));
            });
            assert!(f.lost() && !f.recover() && f.visits() >= 3000);
            assert!(f.plant(m, &s, &cfg).is_err());
            SILENT.store(false, Relaxed);
            let back = Instant::now();
            while !f.recover() {
                assert!(back.elapsed() < Duration::from_secs(5), "{}: its batches never ended", maps[m]);
            }
        }
        // Silent only from just before the end on, it ends on time all the same, and goes on from there.
        let mut late = Vec::new();
        for _ in 0..3 {
            f.plant(m, &s, &cfg).unwrap();
            let until = Instant::now() + Duration::from_millis(100);
            let took = std::thread::scope(|t| {
                t.spawn(|| {
                    std::thread::sleep(Duration::from_millis(80));
                    SILENT.store(true, Relaxed);
                });
                f.run(u32::MAX, Some(until), 3, None).expect("a late answer is no lost one");
                until.elapsed()
            });
            late.push(took);
            SILENT.store(false, Relaxed);
            assert_eq!(f.run(1000, None, 3, None), Ok(1000));
            let (told, n, waiting) = f.told();
            assert!(told.bad == 0 && waiting == 0);
            let at = f.root_at();
            let (nodes, _, acts, _) = f.chip.tree();
            adds_up(&nodes[..n], acts, at).unwrap();
        }
        // (all within 25 ms on a machine that does nothing else, two of three within 100 on one that does: GPUSEARCH_ALONE, as in `flow.rs`)
        late.sort();
        let (at, most) = if std::env::var_os("GPUSEARCH_ALONE").is_some() { (2, 25) } else { (1, 100) };
        assert!(late[at] < Duration::from_millis(most), "{}: they ended {late:?} after their time", maps[m]);
    }
}
