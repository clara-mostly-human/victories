use victris_engine::pvnet::PvNet;
use victris_engine::pvsearch::{on_ground, PvConfig, Search};
use victris_engine::Engine;
use victris_forest::forest::*;
use victris_forest::Tables;
fn main() {
    let e = Engine::shipped("columns-21");
    let mut net = PvNet::load(std::path::Path::new("models/pv/columns-21.json")).unwrap().widened();
    net.one_ages();
    let cfg = PvConfig { even_root: 0.25, lead_at: 256, lanes: [true; 2], odds: [2; 2], corner: [3; 2], reach: true, whole: true, ..PvConfig::default() };
    let how = How { store: 1 << 26, trees: 8, streams: 1, lines: 256, most: 1, waves: 1, out: 1, ring: 1 << 16, ..How::default() };
    let f = alone(how, Tables::new(&e, true).unwrap(), cfg.c, cfg.fpu, cfg.even);
    let g = f.clone();
    std::thread::spawn(move || loop { std::thread::sleep(std::time::Duration::from_millis(300)); println!("waves {:?} lines {:?} full {:?} dropped {:?} used {:?}", g.did[0].waves, g.did[0].lines, g.full, g.dropped, g.used()); });
    let s = e.new_match(1);
    on_ground(Some(f.mind(&net).unwrap().ground(0)));
    let mut a = Search::new(&e, &net, cfg);
    let t = std::time::Instant::now();
    a.iterate(&s, 900);
    println!("{} lines {:?} {:?}", a.visits(), t.elapsed(), a.root()[0].iter().take(8).collect::<Vec<_>>());
}
