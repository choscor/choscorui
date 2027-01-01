#![forbid(unsafe_code)]

mod errors;
mod failure;
mod fault;
mod mailbox;
mod modules;
mod runtime;
mod scheduler;
mod task;
mod watchdog;

pub use failure::Failure;
pub use fault::{Fault, Kind};
pub use mlua;
pub use modules::Module;
pub use runtime::{Runtime, RuntimeBuilder, RuntimeError, TaskHandle};
