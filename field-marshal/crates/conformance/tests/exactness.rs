//! `cargo test` proof that the port matches the official engine.
//!
//! * `ladder_games_fixture` always runs: 60 ladder games played by the official engine
//!   0.24.0 (20 per map, Dec 3-4 2026), checked hash by hash.
//! * `fuzz_games_fixture` always runs: 60 games of the same engine with random legal and
//!   malformed turns, random maps and varied rules (tools/fuzz-oracle.mjs --games 60 --seed 99).
//! * `simulator_plays_our_engine` always runs: the official simulator in sim/, which referees
//!   our bots' practice games, must be of the engine version this port reproduces.
//! * `ladder_replay_corpus` runs when replays are on disk (the corpus is not in git):
//!   every tick hash of every ladder replay must match. Set VICTRIS_REPLAYS to point
//!   somewhere other than <repo>/replays/corpus.

use flate2::read::GzDecoder;
use std::io::Read;
use std::path::{Path, PathBuf};
use victris_engine::replay::{parse_replay, verify_replay};

fn gunzip(path: &Path) -> String {
    let mut out = String::new();
    GzDecoder::new(std::fs::File::open(path).unwrap()).read_to_string(&mut out).unwrap();
    out
}

/// Verifies one replay text; returns (ticks, hashes checked).
fn check(label: &str, text: &str) -> (usize, usize) {
    let replay = parse_replay(text).unwrap_or_else(|e| panic!("{label}: {e}"));
    match verify_replay(&replay) {
        Ok(v) => (v.ticks, v.hashes_checked),
        Err(d) => panic!("{label}: tick {}: {}\nours: {:?}\ntheirs: {:?}", d.tick, d.message, d.ours, d.theirs),
    }
}

/// Checks a fixture that holds 60 replays back to back; returns the number of hashes checked.
fn check_fixture(name: &str) -> usize {
    let text = gunzip(&Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures").join(name));
    let mut starts = Vec::new();
    let mut pos = 0;
    for line in text.split_inclusive('\n') {
        if line.starts_with("{\"type\":\"header\"") {
            starts.push(pos);
        }
        pos += line.len();
    }
    assert_eq!(starts.len(), 60);
    let ends = starts.iter().skip(1).copied().chain([text.len()]);
    starts.iter().zip(ends).enumerate().map(|(i, (&a, b))| check(&format!("{name} game {i}"), &text[a..b]).1).sum()
}

#[test]
fn ladder_games_fixture() {
    let hashes = check_fixture("official-engine-024-60-ladder-games.jsonl.gz");
    assert!(hashes > 10000, "only {hashes} hashes checked");
}

#[test]
fn fuzz_games_fixture() {
    let hashes = check_fixture("official-engine-024-60-fuzz-games.jsonl.gz");
    assert!(hashes > 5000, "only {hashes} hashes checked");
}

#[test]
fn simulator_plays_our_engine() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../sim/arena-sim.mjs");
    let sim = std::fs::read_to_string(&path).unwrap();
    let want = format!("var ENGINE_VERSION = \"{}\";", victris_engine::ENGINE_VERSION);
    let line = sim.lines().find(|l| l.starts_with("var ENGINE_VERSION")).expect("the simulator names its engine version");
    assert_eq!(line, want, "sim/arena-sim.mjs is of another engine: take it from the npm package victris-arena-sim");
}

#[test]
fn ladder_replay_corpus() {
    let dir = std::env::var_os("VICTRIS_REPLAYS")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../replays/corpus"));
    let mut files: Vec<PathBuf> = match std::fs::read_dir(&dir) {
        Ok(d) => d.flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().ends_with(".jsonl.gz")).collect(),
        Err(_) => {
            eprintln!("skipped: no replay corpus at {}", dir.display());
            return;
        }
    };
    files.sort();
    let (mut ticks, mut hashes) = (0, 0);
    for f in &files {
        let (t, h) = check(&f.display().to_string(), &gunzip(f));
        ticks += t;
        hashes += h;
    }
    eprintln!("{} ladder replays, {ticks} ticks, {hashes} hashes matched", files.len());
    assert_eq!(ticks, hashes, "every ladder tick carries a hash");
}
