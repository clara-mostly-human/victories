//! The program as it goes to the ladder: `marshal` in a process of its own, with a scout's file, plays whole games against
//! itself under the ladder's protocol and clock (`fleet::duel`). Nothing in its log may tell of trouble.
//! Only its networks are the small ones of `models/pv`, and it has 30 ms for a move. Where there is a GPU it is used.

use fleet::duel::{duel, Side};
use marshal::policy::Playbook;
use serde_json::Value;
use std::collections::BTreeMap;

#[test]
fn a_scout_plays_whole_games_without_a_fault() {
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("whole-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut book: Value = serde_json::from_str(&std::fs::read_to_string(here.join("../../../fleet/playbooks/isolation-mix.json")).unwrap()).unwrap();
    let nets = here.join("../../models/pv").canonicalize().unwrap().display().to_string();
    let small = |v: &mut Value| for key in ["tree_pv_dir", "tree_pv_gpu_dir"] {
        if v.get(key).is_some() {
            v[key] = nets.clone().into();
        }
    };
    small(&mut book["default"]);
    book["default"]["maps"].as_object_mut().unwrap().values_mut().for_each(small);
    book["default"]["tree_ms"] = 30.into();
    assert!(Playbook::from_json("scout", &book["default"]).tree_ms == 30);
    let file = dir.join("scout.json");
    std::fs::write(&file, book.to_string()).unwrap();
    let side = |name: &str| {
        let logs = dir.join(name);
        let args = ["--bot", name, "--stdio", "--playbooks", file.to_str().unwrap(), "--log-dir", logs.to_str().unwrap()].map(String::from).to_vec();
        Side { program: env!("CARGO_BIN_EXE_marshal").into(), args, logs: Some(logs) }
    };
    let sides = [side("new"), side("old")];
    let games = duel(&sides, 3, 1, 5, || {}, |_| {}).unwrap();
    let mut maps: Vec<&str> = games.iter().map(|g| g.map).collect();
    maps.dedup();
    assert_eq!(maps, ["arena-21", "columns-21"], "the third game is on the second map");
    for g in &games {
        assert!(g.did.iter().all(|d| d.late == 0 && d.refused == 0), "{g:?}");
    }
    for s in &sides {
        let mut kinds = BTreeMap::<String, (u32, String)>::new();
        let mut searched = 0;
        for f in std::fs::read_dir(s.logs.as_ref().unwrap()).unwrap() {
            for line in std::fs::read_to_string(f.unwrap().path()).unwrap().lines() {
                let v: Value = serde_json::from_str(line).unwrap();
                let k = kinds.entry(v["t"].as_str().unwrap().to_string()).or_default();
                k.0 += 1;
                k.1 = line.chars().take(400).collect();
                searched += v["fresh"].as_u64().is_some_and(|n| n > 0) as u32;
            }
        }
        assert_eq!(kinds.keys().map(String::as_str).collect::<Vec<_>>(), ["hello", "match", "tick"], "its log tells of something else: {kinds:?}");
        assert!(searched * 2 > kinds["tick"].0, "only {searched} of {} moves were searched", kinds["tick"].0);
    }
    std::fs::remove_dir_all(dir).unwrap();
}
