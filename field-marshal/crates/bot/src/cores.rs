//! This process's line to the machine's core router (`fleet::cores`, `Playbook::cores_router`).
//!
//! Each search says what it is up against (`think`) and starts on one core at once; the router's
//! answer arrives on another thread, which stores the number of cores in `crate::gpu::CORES`,
//! where the search looks. Until `start` is called every function here does nothing, so the
//! arena, the tests and a bot without the setting search as before.

use fleet::cores::client::Client;
use fleet::cores::Need;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::OnceLock;

static CLIENT: OnceLock<Client> = OnceLock::new();

/// Where the router listens, by the fleet's database (`data/fleet.db`: `data/run/cores.sock`).
/// VICTRIS_CORES_SOCK names another place, for tests.
pub fn sock_path(fleet_db: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("VICTRIS_CORES_SOCK").filter(|p| !p.is_empty()) {
        return Some(p.into());
    }
    Some(fleet_db?.parent()?.join("run").join("cores.sock"))
}

/// Holds this process's searches to one core from now on, and to what the router gives them
/// once it answers. Once per process.
pub fn start(path: PathBuf, bot: &str) {
    CLIENT.get_or_init(|| Client::start(path, bot, Box::new(|cores| crate::gpu::CORES.store(cores, Relaxed))));
}

/// A match has begun.
pub fn game(id: &str, map: &str, opponent: &str) {
    if let Some(c) = CLIENT.get() {
        c.game(id, map, opponent);
    }
}

/// A search begins that can use `most` cores. `need` is only worked out when someone listens.
pub fn think(most: usize, need: impl FnOnce() -> Need) {
    if let Some(c) = CLIENT.get() {
        c.think(most, &need());
    }
}

/// The turn is sent, and the search goes on under it until the next frame, for `ms` at most.
pub fn ponder(most: usize, ms: u64) {
    if let Some(c) = CLIENT.get() {
        c.ponder(most, ms);
    }
}

/// Nothing to search until the next frame: our core is free too.
pub fn rest() {
    if let Some(c) = CLIENT.get() {
        c.rest();
    }
}

/// Cores the last search had on average, for the tick line; none when the turn took no search.
pub fn last_move() -> Option<f64> {
    CLIENT.get()?.last_move()
}

/// The match is over: what the router gave us in it, for the match line.
pub fn over() -> Option<Value> {
    CLIENT.get().map(Client::over)
}
