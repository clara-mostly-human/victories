//! After any pause the next search is as if there had been none, and a chip can be let go at any time. Twenty seconds. Says so and passes where there is no such
//! GPU.

mod common;
use common::{net, tables};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use victris_engine::offers::Offers;
use victris_engine::Engine;
use victris_gpusearch::chip::{open, Chip, Room};
use victris_gpusearch::lines::{Lines, Rules};

static NEVER: AtomicBool = AtomicBool::new(false);

#[test]
fn a_search_after_a_pause_is_like_any_other() {
    let (net, e, room) = (net("arena-21"), Engine::shipped("arena-21"), Room::new(60_000));
    let (s, offers) = (e.new_match(1), Offers::default());
    let made = |waiting: u32| open(vec![(&net, tables(&e))], &room, 256, &NEVER).map(|chip| Lines::new(chip, &Rules::new(waiting, room.positions, room.turns)));
    // (one batch out and one line at a time: every search of the same position is the same)
    let mut l = match made(1) {
        Ok(l) => l,
        Err(why) => return println!("nothing to check on this machine: {why}"),
    };
    let mut roots = Vec::new();
    // (the pauses up to longer than Metal lets anything wait)
    for pause in [0.0, 0.3, 1.0, 1.5, 6.0, 7.0] {
        std::thread::sleep(Duration::from_secs_f64(pause));
        l.chip.stay_ready();
        l.plant(0, &s, &offers).unwrap();
        let from = Instant::now();
        assert_eq!(l.run(2_000, None, 1, None), Ok(2_000), "after {pause} s");
        println!("after {pause} s: 2,000 lines in {:.0} ms", from.elapsed().as_secs_f64() * 1e3);
        roots.push(l.root().map(|l| l.iter().map(|t| t.1).collect::<Vec<_>>()));
    }
    assert!(roots.iter().all(|r| *r == roots[0]), "the lines went elsewhere after a pause");
    drop(l);
    // let go right after a search, and with nothing ever asked
    for lines in [0, 300] {
        let mut l = made(512).unwrap_or_else(|why| panic!("{why}"));
        if lines > 0 {
            l.plant(0, &s, &offers).unwrap();
            l.run(lines, None, 3, None).unwrap();
        }
        let from = Instant::now();
        drop(l);
        assert!(from.elapsed().as_secs_f64() < 2.0, "it took {:.1} s to let go", from.elapsed().as_secs_f64());
    }
}
