use std::path::PathBuf;
use std::sync::OnceLock;

use gtk::{gio, glib};
use rustix::process::{Pid, Resource, Rlimit, getrlimit, setrlimit};
use rustix::termios::tcgetpgrp;
use vte::prelude::*;

/// Tells VTE to use exactly the environment it is given. The parent's would
/// leak `GSK_RENDERER`, which this app sets only for itself (see `ui::run`).
const NO_PARENT_ENVIRONMENT: u32 = 1 << 25;

/// The limit this process was started with.
static CORE_LIMIT: OnceLock<Rlimit> = OnceLock::new();

/// A crash must not write passwords to disk with the rest of the memory.
pub fn disable_core_dumps() {
    let original = getrlimit(Resource::Core);
    // The hard limit stays, so that programs in the terminal get theirs back.
    let limit = Rlimit { current: Some(0), maximum: original.maximum };
    if setrlimit(Resource::Core, limit).is_ok() {
        let _ = CORE_LIMIT.set(original);
    }
}

/// Runs between fork and exec, so it may only make plain system calls.
fn restore_core_dumps() {
    if let Some(original) = CORE_LIMIT.get() {
        let _ = setrlimit(Resource::Core, *original);
    }
}

/// Starts the user's shell, optionally in the folder of another pane's shell.
pub fn spawn_local(
    terminal: &vte::Terminal,
    folder_of: Option<glib::Pid>,
    done: impl FnOnce(Result<glib::Pid, glib::Error>) + 'static,
) {
    let folder = folder_of
        .and_then(|pid| std::fs::read_link(format!("/proc/{}/cwd", pid.0)).ok())
        .filter(|path| path.is_dir())
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from));
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_owned());
    spawn(terminal, folder.as_ref().and_then(|path| path.to_str()), &[&shell], &[], done);
}

/// Starts a program in the terminal with the app's own environment plus `extra`.
pub fn spawn(
    terminal: &vte::Terminal,
    folder: Option<&str>,
    argv: &[&str],
    extra: &[(&str, String)],
    done: impl FnOnce(Result<glib::Pid, glib::Error>) + 'static,
) {
    let environment: Vec<String> = std::env::vars_os()
        .filter_map(|(key, value)| Some((key.into_string().ok()?, value.into_string().ok()?)))
        .filter(|(key, _)| key != "GSK_RENDERER")
        .map(|(key, value)| format!("{key}={value}"))
        .chain(extra.iter().map(|(key, value)| format!("{key}={value}")))
        .collect();
    let environment: Vec<&str> = environment.iter().map(String::as_str).collect();
    terminal.spawn_async(
        vte::PtyFlags::DEFAULT,
        folder,
        argv,
        &environment,
        glib::SpawnFlags::SEARCH_PATH | glib::SpawnFlags::from_bits_retain(NO_PARENT_ENVIRONMENT),
        restore_core_dumps,
        -1,
        gio::Cancellable::NONE,
        done,
    );
}

/// Whether a program other than the shell itself is in the foreground.
pub fn is_busy(terminal: &vte::Terminal, shell: glib::Pid) -> bool {
    let foreground = terminal.pty().and_then(|pty| tcgetpgrp(pty.fd()).ok());
    foreground.map(Pid::as_raw_nonzero).is_some_and(|group| group.get() != shell.0)
}
