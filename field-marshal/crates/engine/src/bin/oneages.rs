//! oneages NET.json OUT.json: the same network with the second block of ages given the weights of the first (`PvNet::one_ages`): the other fighter's moves are then asked
//! the way its lessons taught them, in every program, without a change to it.
use victris_engine::pvnet::PvNet;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let text: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&a[0]).unwrap()).unwrap();
    let mut net = PvNet::load(std::path::Path::new(&a[0])).unwrap();
    net.one_ages();
    net.save(std::path::Path::new(&a[1]), &text["note"]).unwrap();
}
