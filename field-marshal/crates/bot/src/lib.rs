//! The ladder bot: state tracker, policy and session, shared by every bot process.
//!
//! One binary (`marshal`) is started once per bot name. Each process has its own token,
//! log and playbook choices; they share this code and the engine.

// the solver (`storeplay`) names this crate as the binaries do
extern crate self as marshal;

pub mod answers;
pub mod arena;
pub mod end_worth;
pub mod endworth;
pub mod fleet_hook;
pub mod family;
pub mod flight;
pub mod idlemask;
pub mod laidon;
pub mod netall;
pub mod netsolve;
pub mod onetick;
pub mod gather;
pub mod gpu;
pub mod guide;
pub mod policy;
pub mod searched;
pub mod session;
pub mod shotmask;
pub mod situation;
pub mod solved;
pub mod solvedplay;
pub mod store;
pub mod storeplay;
pub mod tracker;
pub mod window;
pub mod worked;
