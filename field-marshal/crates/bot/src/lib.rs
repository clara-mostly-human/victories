//! The ladder bot: state tracker, policy and session, shared by every bot process.
//!
//! One binary (`marshal`) is started once per bot name. Each process has its own token,
//! log and playbook choices; they share this code and the engine.

pub mod arena;
pub mod endworth;
pub mod fleet_hook;
pub mod flight;
pub mod onetick;
pub mod policy;
pub mod session;
pub mod shotmask;
pub mod situation;
pub mod store;
pub mod tracker;
pub mod window;
