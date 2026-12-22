//! Batches that Metal calls done and that the GPU has not worked on. Says so and passes where there is no such GPU.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::{Engine, State};
use victris_gpusearch::flow::{open, Chip, Flow, FlowHow, Lost, Not, HOLLOW};
use victris_gpusearch::tree::adds_up;
use victris_gpusearch::Tables;

static SILENT: AtomicBool = AtomicBool::new(false);

/// After `ms` milliseconds of what `run` does.
fn meanwhile<T>(flag: &'static AtomicBool, ms: u64, run: impl FnOnce() -> T) -> T {
    std::thread::scope(|t| {
        t.spawn(move || {
            std::thread::sleep(Duration::from_millis(ms));
            flag.store(true, Relaxed);
        });
        run()
    })
}

fn usable<C: Chip>(f: &mut Flow<C>) {
    let from = Instant::now();
    while !f.recover() {
        assert!(from.elapsed() < Duration::from_secs(5), "its batches never ended");
    }
}

fn good<C: Chip>(f: &mut Flow<C>, s: &State, cfg: &PvConfig) {
    f.plant(0, s, cfg).unwrap();
    assert_eq!(f.run(3000, None, 3, None), Ok(3000));
    let (told, n, waiting) = f.told();
    assert!(told.bad == 0 && waiting == 0 && f.visits() == 3000);
    let (nodes, _, acts, _) = f.chip.tree();
    adds_up(&nodes[..n], acts, 0).unwrap();
}

#[test]
fn a_batch_that_the_gpu_has_not_worked_on_does_not_count() {
    let net = PvNet::load(std::path::Path::new(&format!("{}/../../models/pv/columns-21.json", env!("CARGO_MANIFEST_DIR")))).unwrap().widened();
    let e = Engine::shipped("columns-21");
    let (s, cfg) = (e.new_match(9), PvConfig::default());
    for armed in [0, 12] {
        let how = FlowHow { known: 16_384, armed, ..FlowHow::with_room(200_000) };
        let mut f = match open(vec![(&net, Tables::new(&e, true).unwrap())], &how, 512, false, &SILENT) {
            Ok(chip) => Flow::new(chip, &how),
            Err(why) => return println!("nothing to check on this machine: {why}"),
        };
        for _ in 0..5 {
            good(&mut f, &s, &cfg);
            let from = Instant::now();
            assert_eq!(meanwhile(&HOLLOW, 20, || f.run(u32::MAX, Some(from + Duration::from_secs(2)), 3, None)), Err(Lost));
            assert!(from.elapsed() < Duration::from_secs(1), "it took {:?} to be seen", from.elapsed());
            assert!(f.lost() && f.visits() >= 3000 && f.told().0.bad == 0);
            // it goes on that way: the next search ends with its first batch
            usable(&mut f);
            assert!(matches!(f.plant(0, &s, &cfg), Err(Not::Lost)));
            HOLLOW.store(false, Relaxed);
            usable(&mut f);
            good(&mut f, &s, &cfg);
            // a search that begins afresh while batches of the one before are still out
            f.run(u32::MAX, Some(Instant::now() + Duration::from_millis(10)), 3, None).unwrap();
            let until = Instant::now() + Duration::from_millis(30);
            meanwhile(&SILENT, 25, || f.run(u32::MAX, Some(until), 3, None)).expect("a late answer is no lost one");
            SILENT.store(false, Relaxed);
            f.forget();
            usable(&mut f);
        }
        good(&mut f, &s, &cfg);
        println!("{armed} hand-overs ahead: as it should be");
    }
}
