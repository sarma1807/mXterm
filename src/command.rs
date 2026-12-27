//! Runs a program without a terminal.

use std::ffi::OsStr;

use gtk::{gio, glib};

/// How a program ended, and what it printed.
pub struct Outcome {
    pub is_successful: bool,
    /// Absent if it was killed.
    pub code: Option<i32>,
    pub output: String,
    pub errors: String,
}

/// Fails only if the program cannot be started, or prints something that is no text.
pub async fn run(
    arguments: &[impl AsRef<OsStr>],
    environment: &[(&'static str, String)],
) -> Result<Outcome, glib::Error> {
    let flags = gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_PIPE;
    let launcher = gio::SubprocessLauncher::new(flags);
    for (name, value) in environment {
        launcher.setenv(name, value, true);
    }
    let arguments: Vec<&OsStr> = arguments.iter().map(AsRef::as_ref).collect();
    let process = launcher.spawn(&arguments)?;
    let (output, errors) = process.communicate_utf8_future(None).await?;
    Ok(Outcome {
        is_successful: process.is_successful(),
        code: process.has_exited().then(|| process.exit_status()),
        output: output.unwrap_or_default().into(),
        errors: errors.unwrap_or_default().trim().to_owned(),
    })
}
