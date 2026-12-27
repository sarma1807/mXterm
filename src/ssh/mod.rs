//! Runs the system's OpenSSH client.

mod arguments;
mod connection;
mod resolve;

pub use arguments::{command_arguments, sftp_arguments, shell_arguments};
pub use connection::{Connection, clean_up_stale, runtime_directory};
pub use resolve::{Resolved, resolve};
