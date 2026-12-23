//! aims MAP PACK HABITS OUT: how likely the best aim of a gun hits, by the shooter's tile, the other's tile and the other's wait
//! (u16, 65535 is for sure; 0 where the two don't see each other): `onepass --aims`, `rates3`.

use victris_engine::crossing::{onepass::gun_hits, Crossing};
use victris_engine::habits::Odds;
use victris_engine::movemap::facts::Facts;
use victris_engine::setuppack::Pack;
use victris_engine::Engine;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let e = Engine::shipped(&args[0]);
    let pack = Pack::from_bytes(&e, &std::fs::read(&args[1]).unwrap()).unwrap();
    let habits: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&args[2]).unwrap()).unwrap();
    let mut weights: Vec<f32> = serde_json::from_value(habits["weights"]["weapons, now"].clone()).unwrap();
    weights.resize(victris_engine::habits::WEIGHTS, 0.0);
    let c = Crossing::new(&e, Facts::of(&e), &pack, weights.clone());
    // (no pad there or to come)
    let mut s = e.new_match(0);
    s.tick = 100;
    s.pads.iter_mut().for_each(|p| (p.available, p.respawn_tick) = (false, 500));
    let v = gun_hits(&e, &c, &Odds::new(Facts::of(&e), &e, &s, 0, &weights));
    let some: Vec<f32> = v.iter().copied().filter(|x| *x > 0.0).collect();
    println!("{}: {} of {} with a shot that can hit, {:.3} on average", args[0], some.len(), v.len(), some.iter().sum::<f32>() / some.len() as f32);
    std::fs::write(&args[3], v.iter().flat_map(|x| ((x.clamp(0.0, 1.0) * 65535.0).round() as u16).to_le_bytes()).collect::<Vec<u8>>()).unwrap();
}
