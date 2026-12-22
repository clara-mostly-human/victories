//! This process's line to the machine's router (`fleet::chip`, `Playbook::chip_router`).
//!
//! Each search says what it is up against (`think`) and begins at once with all it can use; the router's
//! answer arrives on another thread, which stores it in `victris_gpusearch::share::SHARE`, where the search looks before
//! every hand-over. Until `start` is called every function here does nothing, so the
//! arena, the tests and a bot without the setting search as before.

use fleet::chip::client::Client;
use fleet::chip::{Need, Part};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::OnceLock;
use victris_gpusearch::share::{self, SHARE};

static CLIENT: OnceLock<Client> = OnceLock::new();

/// Where the router listens, by the fleet's database (`data/fleet.db`: `data/run/chip.sock`).
/// VICTRIS_CHIP_SOCK names another place, for tests.
pub fn sock_path(fleet_db: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("VICTRIS_CHIP_SOCK").filter(|p| !p.is_empty()) {
        return Some(p.into());
    }
    Some(fleet_db?.parent()?.join("run").join("chip.sock"))
}

/// The router's part as the search reads it.
pub fn as_told(p: Part) -> share::Part {
    share::Part { gpu: p.gpu as f32, wave: p.wave as f32, out: p.out, ane: p.ane, cores: p.cores }
}

/// Holds this process's searches to what the router gives them, once it answers. Once per process.
pub fn start(path: PathBuf, bot: &str) {
    CLIENT.get_or_init(|| {
        Client::start(path, bot, Box::new(|part| {
            SHARE.set(as_told(part));
            // (the search before `gpuflow` looks there)
            crate::gpu::CORES.store(part.cores.max(1) as usize, Relaxed);
        }))
    });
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
        c.think(most, None, &need());
    }
}

/// The turn is sent after `lines` new lines, and the search goes on under it until the next frame, for `ms` at most.
pub fn ponder(most: usize, ms: u64, lines: Option<u64>) {
    if let Some(c) = CLIENT.get() {
        c.ponder(most, ms, lines);
    }
}

/// Nothing to search until the next frame: our part is free. `lines` as with `ponder`.
pub fn rest(lines: Option<u64>) {
    if let Some(c) = CLIENT.get() {
        c.rest(lines);
    }
}

/// Whether the search is to stand still for now, because others are on the clock (only between turns).
pub fn stands_still() -> bool {
    SHARE.now().holds()
}

/// The part of the GPU that the last search had on average, for the tick line; none when the turn took no search.
pub fn last_move() -> Option<f64> {
    CLIENT.get()?.last_move()
}

/// The match is over: what the router gave us in it, for the match line.
pub fn over() -> Option<Value> {
    CLIENT.get().map(Client::over)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fleet::chip::{Router, Rules, Say};
    use victris_gpusearch::share::Purse;

    /// Searches that share a GPU which takes waves one after another, in the order they are handed over. Each needs
    /// `core` seconds between a wave's end and its next one. Their parts of the time, and the part nobody used.
    fn play(parts: &[share::Part], core: f64) -> (Vec<f64>, f64) {
        let costs = |lines: u32| 0.0002 + 0.0008 * (lines.max(1000) as f64 / 4096.0);
        let step = 5e-6;
        let mut queue: std::collections::VecDeque<(usize, f64)> = Default::default();
        let (mut purse, mut out, mut ready) = (vec![Purse::default(); parts.len()], vec![0u8; parts.len()], vec![0.0f64; parts.len()]);
        let (mut used, mut idle, mut ends) = (vec![0.0; parts.len()], 0.0, 0.0);
        let whole = 200_000;
        for k in 0..whole {
            let now = k as f64 * step;
            for i in 0..parts.len() {
                if purse[i].may(now, &parts[i]) && out[i] < parts[i].out && now >= ready[i] {
                    let t = costs(parts[i].lines(4096, 1024));
                    purse[i].pays(t);
                    if queue.is_empty() {
                        ends = now + t;
                    }
                    queue.push_back((i, t));
                    out[i] += 1;
                    ready[i] = now + core;
                }
            }
            let Some(&(i, t)) = queue.front() else {
                idle += step;
                continue;
            };
            if now >= ends {
                queue.pop_front();
                used[i] += t;
                out[i] -= 1;
                ready[i] = ready[i].max(now + core);
                if let Some(next) = queue.front() {
                    ends = now + next.1;
                }
            }
        }
        let time = whole as f64 * step;
        (used.iter().map(|u| u / time).collect(), idle / time)
    }

    /// What the router tells bots that all are on the clock, with these points each.
    fn told(points: &[f64]) -> Vec<(f64, share::Part)> {
        let mut r = Router::new(Rules { sight: [0.0; 3], lost: 0.0, even: 0.0, strong: 100.0, ratings: [0.0, 100.0], ..Rules::default() });
        for (i, p) in points.iter().enumerate() {
            let id = i as u64;
            r.ratings.insert(format!("o{i}"), *p);
            r.hear(id, Say::Hi { bot: format!("b{i}") }, 0);
            r.hear(id, Say::Match { id: "g".into(), map: "arena-21".into(), opponent: format!("o{i}") }, 0);
        }
        for i in 0..points.len() {
            r.hear(i as u64, Say::Think { n: 1, most: 1, can: None, need: Need { hp: Some([60, 60]), gap: Some(1.0), asked_ms: 450.0, cap_ms: 450.0, ..Need::default() } }, i as u64);
        }
        (0..points.len()).map(|i| r.part(i as u64)).map(|(x, p)| (x, as_told(p))).collect()
    }

    #[test]
    fn the_gpu_ends_up_shared_as_the_router_says() {
        for points in [vec![50.0], vec![50.0; 2], vec![100.0, 50.0], vec![100.0, 20.0], vec![100.0, 0.0], vec![100.0, 90.0, 60.0], vec![100.0, 80.0, 0.0], vec![50.0; 5], vec![100.0, 40.0, 10.0, 0.0, 0.0], vec![100.0, 80.0, 60.0, 30.0, 0.0]] {
            let want = told(&points);
            let (got, idle) = play(&want.iter().map(|w| w.1).collect::<Vec<_>>(), 0.0001);
            println!("{points:?}: asked {:?}, got {:?}, idle {idle:.3}", want.iter().map(|w| (w.0 * 1000.0).round() / 10.0).collect::<Vec<_>>(), got.iter().map(|g| (g * 1000.0).round() / 10.0).collect::<Vec<_>>());
            assert!(idle < 0.015, "{points:?}: the GPU stands idle for {idle}");
            for (w, g) in want.iter().zip(&got) {
                assert!((w.0 - g).abs() < 0.015, "{points:?}: asked {}, got {g}", w.0);
            }
        }
    }
}
