use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use gtk::{gio, glib};

use super::arguments::control_path;
use crate::session::Session;

const SUFFIX: &str = "ssh";
const ENDING: &str = "ending";

/// The SSH connection of one tab, shared by its terminals and file panel
/// through a private OpenSSH control socket. Dropping it disconnects.
pub struct Connection {
    pub session: Session,
    control: PathBuf,
}

impl Connection {
    pub fn new(session: Session) -> std::io::Result<Self> {
        let control = runtime_directory()?.join(format!("{}.{SUFFIX}", crate::random::hex::<6>()));
        Ok(Self { session, control })
    }

    pub fn control_path(&self) -> &Path {
        &self.control
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        disconnect(&self.control);
    }
}

/// Holds this process's sockets; only the user can enter it.
pub fn runtime_directory() -> std::io::Result<PathBuf> {
    let directory = glib::user_runtime_dir().join("mXterm");
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&directory)?;
    Ok(directory)
}

/// Ends connections left behind by a crash. Must run in the primary process,
/// before it opens any connection.
pub fn clean_up_stale() {
    let Ok(entries) = runtime_directory().and_then(fs::read_dir) else { return };
    for path in entries.flatten().map(|entry| entry.path()) {
        match path.extension().and_then(OsStr::to_str) {
            Some(SUFFIX) => disconnect(&path),
            // The app ended before it could tidy up after a disconnect.
            Some(ENDING) => drop(fs::remove_file(&path)),
            _ => {}
        }
    }
}

fn disconnect(control: &Path) {
    // Renamed first: a new login must not find the connection being ended.
    let ending = control.with_extension(ENDING);
    if fs::rename(control, &ending).is_err() {
        return;
    }
    let option = control_path(&ending);
    let argv = ["ssh", "-F", "none", &option, "-O", "exit", "--", "unused"].map(OsStr::new);
    let flags = gio::SubprocessFlags::STDOUT_SILENCE | gio::SubprocessFlags::STDERR_SILENCE;
    match gio::Subprocess::newv(&argv, flags) {
        Ok(process) => process.wait_async(gio::Cancellable::NONE, move |_| {
            let _ = fs::remove_file(&ending);
        }),
        Err(_) => {
            let _ = fs::remove_file(&ending);
        }
    }
}
