//! The whole search (`tree_pv_flow`, with this processor in the GPU's place) under a real router: what it says as it
//! begins, and that it holds back while another bot with more at stake is on the clock, and no longer.
//! A test of its own, because the counters, the stand-in and the line to the router are the process's.

use fleet::chip::client::Client;
use fleet::chip::serve::{listen, route, World};
use fleet::chip::{Moved, Need, Part};
use marshal::arena::play;
use marshal::gpuflow::{wait, COUNTS, STAND_IN, STORES};
use marshal::policy::Playbook;
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use victris_engine::Engine;
use victris_gpusearch::share::{self, SHARE};

#[test]
fn the_search_holds_back_for_a_bot_with_more_at_stake() {
    let nets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv");
    let nets = nets.to_str().unwrap();
    let gpu = std::env::temp_dir().join(format!("chipflow-{}", std::process::id()));
    std::fs::create_dir_all(&gpu).unwrap();
    let dir = gpu.to_str().unwrap();
    assert_eq!(marshal::gpu::wait(dir), 0);
    std::fs::copy(format!("{nets}/columns-21.json"), gpu.join("columns-21.json")).unwrap();
    let book = Playbook::from_json("test", &json!({ "tree_ms": 5000, "hard_ms": 60_000, "tree_iters": 200, "tree_pv_dir": nets, "tree_pv_gpu_dir": dir, "tree_pv_fog_ticks": 10, "tree_pv_ponder": 520, "tree_pv_nodes": 2000, "tree_pv_flow": true, "tree_pv_flow_nodes": 10_000, "tree_pv_flow_waiting": 64, "tree_pv_flow_out": 2, "tree_pv_flow_least": 0.0 }));
    STAND_IN.store(true, Relaxed);
    STORES.store(2, Relaxed);
    assert_eq!(wait(dir, book.flow_ways()), 1);

    let sock = gpu.join("chip.sock");
    let listener = listen(&sock).unwrap();
    let (stop, moves) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(Vec::<Moved>::new())));
    let (s, m) = (stop.clone(), moves.clone());
    let router = std::thread::spawn(move || route(listener, Arc::new(Mutex::new(World::default())), |x, _| m.lock().unwrap().push(x), &|| s.load(Relaxed)));
    marshal::chip::start(sock.clone(), "us");
    let soon = |what: &str, f: &dyn Fn() -> bool| {
        let t = Instant::now();
        while !f() {
            assert!(t.elapsed() < Duration::from_secs(5), "never: {what}");
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    let begin = || marshal::chip::think(1, || Need { cap_ms: 9000.0, asked_ms: 9000.0, hp: Some([50, 50]), ..Default::default() });
    let other = Client::start(sock.clone(), "other", Box::new(|_| {}));
    soon("the other is there", &|| other.linked());
    // (its turn is always due before ours: what it gives away it cannot make up for later)
    let (on, over) = (Arc::new(AtomicBool::new(false)), stop.clone());
    let o = on.clone();
    let speaks = std::thread::spawn(move || {
        while !over.load(Relaxed) {
            if o.load(Relaxed) {
                other.think(1, None, &Need { seen: true, away: Some(1), hp: Some([30, 60]), cap_ms: 100.0, asked_ms: 100.0, ..Default::default() });
            } else {
                other.rest(None);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    });
    let held = || [5, 6].map(|i| COUNTS[i].load(Relaxed));

    // alone: nothing holds it back
    begin();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(SHARE.now(), share::Part::WHOLE);
    let was = held();
    let g = play(&Engine::shipped("columns-21"), 21, [&book, &book]);
    let now = held();
    println!("alone: {} ticks, {} batches, {} held back", g.ticks, now[0] - was[0], now[1] - was[1]);
    assert!(now[0] > was[0] + 1000 && now[1] == was[1]);
    // the other is on the clock, close to its opponent and behind
    on.store(true, Relaxed);
    std::thread::sleep(Duration::from_millis(50));
    begin();
    soon("we are held back", &|| SHARE.now().wave < 1.0 && SHARE.now().gpu < 0.5);
    let was = held();
    let g = play(&Engine::shipped("columns-21"), 22, [&book, &book]);
    let now = held();
    println!("beside it: {} ticks, {} batches, {} held back", g.ticks, now[0] - was[0], now[1] - was[1]);
    // (every search begins with all it can use, until the router has answered)
    assert!((now[1] - was[1]) * 2 > now[0] - was[0], "it did not hold back");
    // it is done: all of it again
    on.store(false, Relaxed);
    begin();
    soon("all of it", &|| SHARE.now() == share::Part::WHOLE);

    stop.store(true, Relaxed);
    router.join().unwrap();
    speaks.join().unwrap();
    // what the search said as it began: the lines it went on with, and its moves close together or not
    let moves = moves.lock().unwrap();
    let ours: Vec<&Moved> = moves.iter().filter(|m| m.bot == "us" && m.need.tick > 0).collect();
    let on = ours.iter().filter(|m| m.need.have > 0).count();
    println!("{} moves of ours, {on} went on with lines from the one before", ours.len());
    assert!(ours.len() > 100 && on > 20);
    assert!(ours.iter().all(|m| m.first > 0.0 && m.need.hp.is_some()) && Part::WHOLE.cores == 1);
    let _ = std::fs::remove_dir_all(&gpu);
}
