#![forbid(unsafe_code)]

mod failure;
mod fault;
mod libraries;
mod mailbox;
mod modules;
mod runtime;
mod scheduler;
mod watchdog;

pub use failure::Failure;
pub use fault::{Fault, Kind};
pub use mlua;
pub use modules::Module;
pub use runtime::{Runtime, RuntimeBuilder, RuntimeError, TaskHandle};
