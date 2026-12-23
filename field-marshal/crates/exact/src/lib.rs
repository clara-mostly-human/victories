//! Exact play over the next few ticks, asked for one position: what it is worth in hp when both play for hp (a kill counts for
//! 130 more), and what each first move gives up. `Exact::ask` is the way in.
//!
//! `solver.rs` is the solver of `grow3` (commit 64ee1e7b1) as it stands, without its command line; `onetick`, `endworth`, `flight`,
//! `window`, `store` and `situation` are the parts of the bot crate of that commit it stands on. Changed since: what counts at the end is set
//! for each solve (`endworth::During`), and can hold what every place is worth then (`endworth::Places`).

#[allow(dead_code)]
pub mod endworth;
#[allow(dead_code)]
mod flight;
#[allow(dead_code)]
mod onetick;
#[allow(dead_code)]
pub mod situation;
#[allow(dead_code, unused_imports)]
mod solver;
#[allow(dead_code)]
mod store;
#[allow(dead_code)]
mod window;

pub mod layers;

pub use solver::ask::{go_of, Answer, Ask, Exact, Risk, GOES};

/// (the solver's own reports, which nobody asks for here)
mod session {
    pub fn turn_json(_: i32, _: &victris_engine::RawTurn, _: &victris_engine::Engine) -> serde_json::Value {
        serde_json::Value::Null
    }
}
