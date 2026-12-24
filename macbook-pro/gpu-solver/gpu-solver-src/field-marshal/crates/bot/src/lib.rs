//! The ladder bot: state tracker, policy and session, shared by every bot process.
//!
//! One binary (`marshal`) is started once per bot name. Each process has its own token,
//! log and playbook choices; they share this code and the engine.

pub mod arena;
pub mod fleet_hook;
#[cfg(feature = "gpu")]
pub mod feed;
pub mod flight;
#[cfg(feature = "gpu")]
pub mod mill;
pub mod onetick;
pub mod policy;
pub mod session;
pub mod store;
pub mod tracker;
pub mod window;
