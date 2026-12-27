//! The optional entry in the desktop's app menu.
//!
//! The app runs without being installed, so this is the only thing it ever adds
//! to the desktop, and only when asked.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use gtk::glib;

use crate::app_info::{APP_ID, COMPILE_NAME, DISPLAY_NAME};

pub const ICON: &[u8] = include_bytes!("../../resources/icon.svg");

/// Named after the application ID, which is how GNOME links a window to it.
fn entry_path() -> PathBuf {
    glib::user_data_dir().join(format!("applications/{APP_ID}.desktop"))
}

fn icon_theme() -> PathBuf {
    glib::user_data_dir().join("icons/hicolor")
}

fn icon_path() -> PathBuf {
    icon_theme().join(format!("scalable/apps/{COMPILE_NAME}.svg"))
}

pub fn exists() -> bool {
    entry_path().exists()
}

pub fn add() -> io::Result<()> {
    let program = start_script(&std::env::current_exe()?);
    write(&icon_path(), ICON)?;
    // GNOME looks for new icons only when the date of this folder has changed.
    fs::File::open(icon_theme())?.set_modified(SystemTime::now())?;
    write(&entry_path(), entry(&program)?.as_bytes())
}

/// The archives for other systems have a script that checks the system before it starts
/// the app, which is next to it with `.bin` added to its name.
fn start_script(program: &Path) -> PathBuf {
    let script = program.with_extension("");
    let is_app = program.extension().is_some_and(|extension| extension == "bin");
    if is_app && script.is_file() { script } else { program.to_owned() }
}

pub fn remove() -> io::Result<()> {
    for path in [entry_path(), icon_path()] {
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

fn write(path: &Path, content: &[u8]) -> io::Result<()> {
    fs::create_dir_all(path.parent().expect("both paths have a folder"))?;
    fs::write(path, content)
}

fn entry(program: &Path) -> io::Result<String> {
    let program = program
        .to_str()
        .filter(|path| !path.chars().any(char::is_control))
        .ok_or_else(|| io::Error::other("the app is in a folder whose name cannot be used"))?;
    Ok(format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={}\n\
         Comment=Terminal and SSH client\n\
         Exec={}\n\
         Icon={COMPILE_NAME}\n\
         Terminal=false\n\
         Categories=System;TerminalEmulator;\n\
         Keywords=ssh;sftp;terminal;shell;\n\
         StartupNotify=true\n",
        DISPLAY_NAME.replace('\\', "\\\\"),
        quote(program)
    ))
}

/// Quotes a path for `Exec`: first as an argument, then as a string value.
fn quote(path: &str) -> String {
    let mut quoted = String::from("\"");
    for c in path.chars() {
        match c {
            '"' | '`' | '$' | '\\' => quoted.extend(['\\', c]),
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted.replace('\\', "\\\\")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_starts_the_script_if_there_is_one() {
        let folder = tempfile::tempdir().unwrap();
        let (script, app) = (folder.path().join("app"), folder.path().join("app.bin"));
        assert_eq!(start_script(&app), app);
        fs::write(&script, "").unwrap();
        assert_eq!(start_script(&app), script);
        assert_eq!(start_script(&script), script);
    }

    /// Reads the entry the way GLib does when it starts an app.
    #[test]
    fn any_folder_name_survives_quoting() {
        for name in ["plain", "with space", "50%f", "quo\"te", "a$HOME`b`", "back\\slash"] {
            let program = format!("/opt/{name}/app");
            let text = entry(Path::new(&program)).unwrap();
            let keys = glib::KeyFile::new();
            keys.load_from_data(&text, glib::KeyFileFlags::NONE).unwrap();
            let command = keys.string("Desktop Entry", "Exec").unwrap();
            let arguments = glib::shell_parse_argv(command.replace("%%", "%")).unwrap();
            assert_eq!(arguments, [program.as_str()], "{text}");
        }
        assert!(entry(Path::new("/opt/new\nline")).is_err());
    }
}
