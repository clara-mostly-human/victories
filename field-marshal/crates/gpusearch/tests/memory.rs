//! A bot hands the GPU some two thousand batches a move for days: nothing of a batch may stay behind.
//! Twenty seconds. Says so and passes where there is no such GPU.

use std::sync::atomic::AtomicBool;
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::Engine;
use victris_gpusearch::flow::{open, Flow, FlowHow, PATIENT, SLOTS};
use victris_gpusearch::Tables;

static NEVER: AtomicBool = AtomicBool::new(false);

/// The memory this process has now, in MB: on a Mac its footprint, which counts what it holds of the GPU's driver too
/// (its resident memory does not: a build that kept every batch passed with that).
fn held() -> f64 {
    #[cfg(target_os = "macos")]
    {
        extern "C" {
            fn proc_pid_rusage(pid: i32, kind: i32, to: *mut [u64; 64]) -> i32;
        }
        let mut r = [0; 64];
        assert_eq!(unsafe { proc_pid_rusage(std::process::id() as i32, 0, &mut r) }, 0);
        // (ri_phys_footprint: after the 16 bytes of the name and seven numbers)
        r[9] as f64 / 1e6
    }
    #[cfg(not(target_os = "macos"))]
    {
        extern "C" {
            fn getrusage(who: i32, to: *mut [i64; 18]) -> i32;
        }
        let mut r = [0; 18];
        assert_eq!(unsafe { getrusage(0, &mut r) }, 0);
        // (two times of day come first)
        r[4] as f64 / 1e3
    }
}

#[test]
fn nothing_of_a_batch_stays_behind() {
    let net = PvNet::load(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../models/pv/arena-21.json"))).unwrap().widened();
    let e = Engine::shipped("arena-21");
    for armed in [0, 12] {
        let how = FlowHow { armed, ..FlowHow::with_room(20_000) };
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
            held()
        };
        let before = batches(3000);
        let after = batches(20_000);
        println!("20,000 batches, {armed} written down ahead: {before:.1} MB before them, {after:.1} MB after");
        // (a command buffer that is kept is 1.6 kB: 32 MB)
        assert!(after - before < 8.0, "{:.0} bytes stay behind a batch", (after - before) * 1e6 / 20_000.0);
    }
}
