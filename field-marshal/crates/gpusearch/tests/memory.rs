//! A bot hands the GPU some two thousand batches a move for days: nothing of a batch may stay behind.
//! Ten seconds. Says so and passes where there is no such GPU.

use std::sync::atomic::AtomicBool;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::Engine;
use victris_gpusearch::flow::{open, Flow, FlowHow, PATIENT, SLOTS};
use victris_gpusearch::Tables;

static NEVER: AtomicBool = AtomicBool::new(false);

/// The most memory this process ever had, in MB.
fn most() -> f64 {
    extern "C" {
        fn getrusage(who: i32, to: *mut [i64; 18]) -> i32;
    }
    let mut r = [0; 18];
    assert_eq!(unsafe { getrusage(0, &mut r) }, 0);
    // (two times of day come first; in bytes on a Mac, in kB elsewhere)
    r[4] as f64 / if cfg!(target_os = "macos") { 1e6 } else { 1e3 }
}

#[test]
fn nothing_of_a_batch_stays_behind() {
    let net = PvNet::load(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../models/pv/arena-21.json"))).unwrap().widened();
    let e = Engine::shipped("arena-21");
    let how = FlowHow::with_room(20_000);
    let chip = match open(vec![(&net, Tables::new(&e, true).unwrap())], &how, 64, false, &NEVER) {
        Ok(chip) => chip,
        Err(why) => return println!("nothing to check on this machine: {why}"),
    };
    // (a search first, so that everything there is has been touched)
    let mut f = Flow::new(chip, &how);
    f.plant(0, &e.new_match(1), &PvConfig::default()).unwrap();
    f.run(10_000, None, 3, None).unwrap();
    let mut batches = |count: usize| {
        for i in 0..count {
            // (the last asks once more, whose lists would fill the store after a while)
            if i % 100 == 0 {
                f.chip.clear();
            }
            f.chip.start(i % SLOTS, 1);
            assert_eq!(f.chip.done(i % SLOTS, PATIENT), Ok(true));
        }
        most()
    };
    let before = batches(3000);
    let after = batches(20_000);
    println!("20,000 batches: {before:.1} MB at most before them, {after:.1} MB after");
    // (a command buffer that is kept is 1.6 kB: 32 MB)
    assert!(after - before < 8.0, "{:.0} bytes stay behind a batch", (after - before) * 1e6 / 20_000.0);
}
