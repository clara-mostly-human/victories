//! The program as it goes to the ladder: `marshal` in a process of its own, with a bot's file, plays whole games against
//! itself under the ladder's protocol and clock (`fleet::duel`). Nothing in its log may tell of trouble.
//! Only its networks are the small ones of `models/pv`, and the processor alone works them out.

use fleet::duel::{duel, Side};
use serde_json::Value;
use std::collections::BTreeMap;

fn here() -> std::path::PathBuf { std::path::Path::new(env!("CARGO_MANIFEST_DIR")).into() }
fn nets() -> String { here().join("../../models/pv").canonicalize().unwrap().display().to_string() }

/// `games` games of the program against itself, which thinks as `pace` says. The maps they were on, and of each side how many moves it had and how many it searched.
fn played(name: &str, games: u32, pace: [&str; 2]) -> (Vec<&'static str>, [(u32, u32); 2]) {
    let dir = std::env::temp_dir().join(format!("whole-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("bot.json");
    std::fs::write(&file, serde_json::json!({ "networks": nets(), "on": "processor" }).to_string()).unwrap();
    let sides = ["new", "old"].map(|name| {
        let logs = dir.join(name);
        let args = ["--bot", name, "--stdio", "--playbooks", file.to_str().unwrap(), "--log-dir", logs.to_str().unwrap(), pace[0], pace[1]].map(String::from).to_vec();
        Side { program: env!("CARGO_BIN_EXE_marshal").into(), args, logs: Some(logs) }
    });
    let games = duel(&sides, games, 1, 5, || {}, |_| {}).unwrap();
    for g in &games { assert!(g.did.iter().all(|d| d.late == 0 && d.refused == 0), "{g:?}"); }
    let moves = sides.each_ref().map(|s| {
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
        (kinds["tick"].0, searched)
    });
    std::fs::remove_dir_all(dir).unwrap();
    let mut maps: Vec<&str> = games.iter().map(|g| g.map).collect();
    maps.dedup();
    (maps, moves)
}
#[test]
fn a_bot_plays_whole_games_without_a_fault() {
    // a hundred lines a move, however long they take: every move is searched, on a busy machine too
    let (maps, moves) = played("lines", 3, ["--lines", "100"]);
    assert_eq!(maps, ["arena-21", "columns-21"], "the third game is on the second map");
    assert!(moves.iter().all(|(all, searched)| *all > 100 && all == searched), "moves, and those that were searched: {moves:?}");
    // by the clock, as on the ladder: no turn comes too late
    let (_, moves) = played("clock", 1, ["--think-ms", "30"]);
    assert!(moves.iter().all(|(all, searched)| *all > 50 && *searched > 0), "moves, and those that were searched: {moves:?}");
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
