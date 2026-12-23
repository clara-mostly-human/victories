//! The ladder bot: state tracker, policy and session, shared by every bot process.
//!
//! One binary (`marshal`) is started once per bot name. Each process has its own token,
//! log and playbook choices; they share this code and the engine.

pub mod arena;
pub mod fleet_hook;
pub mod family;
pub mod flight;
pub mod gpu;
pub mod policy;
pub mod session;
pub mod situation;
pub mod laidon;
pub mod narrow;
pub mod shotmask;
pub mod worked;
pub mod solved;
pub mod store;
pub mod tracker;
pub mod window;
