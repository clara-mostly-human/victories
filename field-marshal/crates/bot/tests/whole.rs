//! The program as it goes to the ladder: `marshal` in a process of its own, with a scout's file, plays whole games against
//! itself under the ladder's protocol and clock (`fleet::duel`). Nothing in its log may tell of trouble.
//! Only its networks are the small ones of `models/pv`, and it has 30 ms for a move. Where there is a GPU it is used.

use fleet::duel::{duel, Side};
use marshal::policy::Playbook;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Mutex;

fn here() -> std::path::PathBuf { std::path::Path::new(env!("CARGO_MANIFEST_DIR")).into() }
fn nets() -> String { here().join("../../models/pv").canonicalize().unwrap().display().to_string() }

#[test]
fn a_scout_plays_whole_games_without_a_fault() {
    let mut book: Value = serde_json::from_str(&std::fs::read_to_string(here().join("../../../fleet/playbooks/isolation-mix.json")).unwrap()).unwrap();
    let small = |v: &mut Value| for key in ["tree_pv_dir", "tree_pv_gpu_dir"] {
        if v.get(key).is_some() {
            v[key] = nets().into();
        }
    };
    small(&mut book["default"]);
    book["default"]["maps"].as_object_mut().unwrap().values_mut().for_each(small);
    book["default"]["tree_ms"] = 30.into();
    assert!(Playbook::from_json("scout", &book["default"]).tree_ms == 30);
    whole_games("scout", &book, &[]);
}

/// A bot whose file has its networks and what works them out, and nothing else.
#[test]
fn a_bot_with_the_one_search_plays_whole_games_without_a_fault() {
    whole_games("mind", &serde_json::json!({ "networks": nets(), "on": "processor" }), &["--think-ms", "30"]);
}

/// A word that isn't known, or a folder without networks: the program says so and ends, and doesn't play on without.
#[test]
fn a_wrong_file_stops_the_start() {
    use marshal::mind::file::read;
    let wrong = |v: Value| read(&v).err().expect("it was taken for right");
    assert!(wrong(serde_json::json!({ "networks": nets(), "on": "processor", "tree_ms": 30 })).contains("tree_ms"));
    assert!(wrong(serde_json::json!({ "networks": "/nowhere", "on": "processor" })).contains("/nowhere"));
    assert!(wrong(serde_json::json!({ "networks": nets() })).contains("on"));
}

/// One pair of bots at a time: each of them works out its tables on every core when it starts, and its first `hello` has a minute.
static ALONE: Mutex<()> = Mutex::new(());

fn whole_games(name: &str, book: &Value, more: &[&str]) {
    let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("whole-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("bot.json");
    std::fs::write(&file, book.to_string()).unwrap();
    let side = |name: &str| {
        let logs = dir.join(name);
        let args = ["--bot", name, "--stdio", "--playbooks", file.to_str().unwrap(), "--log-dir", logs.to_str().unwrap()].iter().chain(more).map(|a| a.to_string()).collect();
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
