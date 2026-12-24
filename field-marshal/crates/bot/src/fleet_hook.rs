//! Every match into the fleet's shared store: a row as it begins, and its result as it ends. A failure here (store locked, disk full, anything) never
//! reaches the match.

use crate::session::{Listener, MatchInfo};
use fleet::store::{now_ms, MatchStart, Store};
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;

pub struct FleetHook {
    pub db: PathBuf,
    pub bot: String,
    pub version: String,
    pub release: Option<String>,
    /// names of our own bots; games against them are marked
    pub ours: Vec<String>,
    store: Option<Store>,
}

impl FleetHook {
    pub fn new(db: PathBuf, bot: &str, version: &str, release: Option<String>, ours: Vec<String>) -> FleetHook {
        FleetHook { db, bot: bot.to_string(), version: version.to_string(), release, ours, store: None }
    }

    /// Opens the store on first use and again after any failure. Waits are short: `hello`
    /// must be answered within the server's startup limit.
    fn store(&mut self) -> Option<&mut Store> {
        if self.store.is_none() {
            match Store::open(&self.db, Duration::from_millis(1500)) {
                Ok(s) => self.store = Some(s),
                Err(e) => eprintln!("[{}] fleet store unavailable: {e}", self.bot),
            }
        }
        self.store.as_mut()
    }

    fn start(&self, m: &MatchInfo) -> MatchStart {
        MatchStart {
            match_id: m.match_id.clone(),
            bot: self.bot.clone(),
            version: self.version.clone(),
            release: self.release.clone(),
            opponent: m.opponent.clone(),
            map: m.map.clone(),
            seat: m.seat,
            seed: m.seed,
        }
    }
}

impl Listener for FleetHook {
    fn begun(&mut self, m: &MatchInfo, plays: &str) {
        let start = self.start(m);
        let ours = self.ours.contains(&m.opponent);
        let bot = self.bot.clone();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let Some(store) = self.store() else { return };
            if let Err(e) = store.match_started(&start, plays, None, ours, "live", now_ms()) { eprintln!("[{bot}] fleet match not stored: {e}"); }
        }));
        if result.is_err() { self.store = None; }
    }

    fn ended(&mut self, _m: &MatchInfo, line: &Value) {
        let bot = self.bot.clone();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let Some(store) = self.store() else { return false };
            match store.match_finished(&bot, line, now_ms()) {
                Ok(_) => true,
                Err(e) => {
                    eprintln!("[{bot}] fleet result not stored: {e}");
                    false
                }
            }
        }));
        if !matches!(result, Ok(true)) {
            self.store = None; // open afresh next time; `fleet ingest` recovers the row from the log
        }
    }
}
