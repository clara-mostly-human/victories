//! The ladder bot: state tracker, policy and session, shared by every bot process.
//!
//! One binary (`marshal`) is started once per bot name. Each process has its own token,
//! log and playbook choices; they share this code and the engine.

// the solver (`storeplay`) names this crate as the binaries do
extern crate self as marshal;

pub mod arena;
pub mod fleet_hook;
pub mod flight;
pub mod onetick;
pub mod policy;
pub mod session;
pub mod store;
pub mod storeplay;
pub mod tracker;
pub mod window;
