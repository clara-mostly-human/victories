//! Batches wait on the GPU for the core's word (`shim.m`), and Metal breaks off what has waited for five seconds. So none may
//! be left waiting when nothing is searched: after any pause the next batch comes back as if there had been none, and a chip
//! can be let go at any time. Twenty seconds. Says so and passes where there is no such GPU.

use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::PvConfig;
use victris_engine::Engine;
use victris_gpusearch::flow::{open, Flow, FlowHow};
use victris_gpusearch::Tables;

static NEVER: AtomicBool = AtomicBool::new(false);

#[test]
fn a_search_after_a_pause_is_like_any_other() {
    let net = PvNet::load(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../models/pv/arena-21.json"))).unwrap().widened();
    let e = Engine::shipped("arena-21");
    let how = FlowHow { armed: 12, ..FlowHow::with_room(60_000) };
    let (s, cfg) = (e.new_match(1), PvConfig::default());
    let made = || open(vec![(&net, Tables::new(&e, true).unwrap())], &how, 256, false, &NEVER);
    let chip = match made() {
        Ok(chip) => chip,
        Err(why) => return println!("nothing to check on this machine: {why}"),
    };
    let mut f = Flow::new(chip, &how);
    let mut roots = Vec::new();
    // (the pauses about as long as it takes until none is left waiting, and longer than Metal waits)
    for pause in [0.0, 0.3, 0.95, 1.0, 1.05, 1.5, 6.0, 7.0] {
        std::thread::sleep(Duration::from_secs_f64(pause));
        f.chip.stay_ready();
        f.plant(0, &s, &cfg).unwrap();
        let from = Instant::now();
        // (one batch out and one line at a time: every search of the same position is the same)
        f.under_way(1);
        let lines = f.run(2_000, None, 1, None);
        assert_eq!(lines, Ok(2_000), "after {pause} s");
        println!("after {pause} s: 2,000 lines in {:.0} ms", from.elapsed().as_secs_f64() * 1e3);
        roots.push(f.root().map(|l| l.iter().map(|t| t.1).collect::<Vec<_>>()));
    }
    assert!(roots.iter().all(|r| *r == roots[0]), "the lines went elsewhere after a pause");
    drop(f);
    // let go right after a search, and with nothing ever asked
    for lines in [0, 300] {
        let mut f = Flow::new(made().unwrap(), &how);
        if lines > 0 {
            f.plant(0, &s, &cfg).unwrap();
            f.run(lines, None, 3, None).unwrap();
        }
        let from = Instant::now();
        drop(f);
        assert!(from.elapsed().as_secs_f64() < 2.0, "it took {:.1} s to let go", from.elapsed().as_secs_f64());
    }
}
