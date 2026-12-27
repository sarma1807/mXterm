//! The terminal widget's environment, colours and processes.

mod palette;
mod process;

pub use palette::Palette;
pub use process::{disable_core_dumps, is_busy, spawn, spawn_local};
