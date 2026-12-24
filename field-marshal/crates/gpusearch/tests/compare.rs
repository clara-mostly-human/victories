//! `compare play`: whole games between two ways to search, the judge of every change to the search.

#[allow(dead_code)]
#[path = "../examples/compare.rs"]
mod compare;

use victris_engine::pvnet::PvNet;
use victris_engine::Engine;

/// Each start is played twice with the seats swapped, so a way against itself comes out even: one game mirrors the other. And one that looks at far more lines
/// wins: the points are the first way's.
#[test]
fn a_way_is_level_with_itself_and_loses_to_one_that_searches_more() {
    let (map, ways) = ("columns-21", |a: &str, b: &str| [a.to_string(), b.to_string()]);
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../models/pv");
    let (e, net) = (Engine::shipped(map), PvNet::load(&folder.join(format!("{map}.json"))).expect("the shipped network").widened());
    let same = compare::play(&e, &net, 0, 4, &ways("g200pw16b16", "g200pw16b16"));
    assert!(same.chunks(2).all(|p| p[0] + p[1] == 1.0), "{same:?}");
    let more = compare::play(&e, &net, 0, 6, &ways("g1500pw16b16", "g20pw16b16"));
    assert!(more.iter().sum::<f64>() >= 5.0, "{more:?}");
}
