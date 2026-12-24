//! The ladder bot: what it knows of the match (`tracker`), what it plays (`mind`) and its conversation with the ladder (`session`).
//!
//! One binary (`marshal`) is started once per bot name. Each process has its own token, log and file; they share this code and the engine.

pub mod dark;
pub mod fleet_hook;
pub mod link;
pub mod mind;
pub mod session;
pub mod tracker;
