mod app_info;
mod askpass;
mod command;
mod config;
#[cfg(feature = "dev-hooks")]
mod dev_hooks;
mod incus;
mod random;
mod session;
mod sftp;
mod ssh;
mod terminal;
mod ui;
mod vault;

use std::process::ExitCode;

fn main() -> ExitCode {
    // `ssh` started this process to ask for a password.
    if askpass::helper::is_requested() {
        return askpass::helper::run();
    }
    match std::env::args().nth(1).as_deref() {
        None if !has_desktop() => {
            eprintln!(
                "{} needs a graphical desktop, and there is none here.",
                app_info::DISPLAY_NAME
            );
            ExitCode::FAILURE
        }
        None => ui::run(),
        Some("--version" | "-V") => {
            println!(
                "{} {} ({})",
                app_info::DISPLAY_NAME,
                app_info::VERSION,
                app_info::VERSION_DATE
            );
            ExitCode::SUCCESS
        }
        Some("--help" | "-h") => {
            println!(
                "Usage: {} [--version | --help]\n\nStarts {}, a terminal and SSH client.",
                app_info::COMPILE_NAME,
                app_info::DISPLAY_NAME
            );
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("{}: unknown option {other}", app_info::COMPILE_NAME);
            ExitCode::from(2)
        }
    }
}

/// GTK also finds a Wayland desktop by its usual socket, without any variable.
fn has_desktop() -> bool {
    let is_set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    let socket = || {
        let folder = std::env::var_os("XDG_RUNTIME_DIR")?;
        Some(std::path::Path::new(&folder).join("wayland-0").exists())
    };
    is_set("WAYLAND_DISPLAY") || is_set("DISPLAY") || socket().unwrap_or(false)
}
