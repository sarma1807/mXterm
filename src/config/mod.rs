//! Settings, kept in `config.toml`.

mod store;

use serde::{Deserialize, Serialize};

pub use store::{Store, directory, write_private};

use crate::session::{IncusHost, Session};

/// Raise this when the format changes incompatibly, and migrate older files
/// (after backing them up) in [`Store::load`].
///
/// 1: settings and sessions. 2: adds sub-folders and Incus hosts, which an
/// older app would drop without a word. 3: adds groups of containers, likewise.
pub const FORMAT_VERSION: u32 = 3;

/// Part of a standard Rocky Linux 10 installation.
pub const DEFAULT_FONT: &str = "Red Hat Mono 14";

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Config {
    /// Always written, and checked before anything else in the file is trusted.
    pub version: u32,
    /// Every folder, also empty ones; see `Config::tidy_folders`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<String>,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sessions: Vec<Session>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub incus: Vec<IncusHost>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: FORMAT_VERSION,
            folders: Vec::new(),
            settings: Settings::default(),
            sessions: Vec::new(),
            incus: Vec::new(),
        }
    }
}

impl Config {
    /// Adds a session for this computer the first time the app runs, unless there is
    /// one already.
    pub fn add_local_session(&mut self) {
        if std::mem::replace(&mut self.settings.local_session_added, true) {
            return;
        }
        if !self.sessions.iter().any(Session::is_local) {
            self.sessions.push(Session {
                id: Session::new_id(),
                name: "This Computer".to_owned(),
                host: "localhost".to_owned(),
                ..Session::default()
            });
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Settings {
    pub theme: Theme,
    /// A Pango font such as "Monospace 11"; [`DEFAULT_FONT`] when absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    pub scrollback_lines: u32,
    /// In pixels, once the user has dragged its edge.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sidebar_width: Option<u32>,
    /// For a few seconds, unless a key or the mouse is used.
    pub show_about_at_start: bool,
    /// Set once, so that the session for this computer stays away when deleted.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub local_session_added: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            font: None,
            scrollback_lines: 10_000,
            sidebar_width: None,
            show_about_at_start: true,
            local_session_added: false,
        }
    }
}

impl Settings {
    pub fn font(&self) -> &str {
        self.font.as_deref().unwrap_or(DEFAULT_FONT)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    System,
    Light,
    Dark,
}

impl Theme {
    pub fn name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        [Self::System, Self::Light, Self::Dark].into_iter().find(|theme| theme.name() == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_for_this_computer_is_added_once() {
        let mut config = Config::default();
        config.add_local_session();
        assert_eq!(config.sessions.len(), 1);
        config.sessions[0].validate().unwrap();
        // Deleted by the user.
        config.sessions.clear();
        config.add_local_session();
        assert!(config.sessions.is_empty());
    }

    #[test]
    fn an_existing_session_for_this_computer_is_enough() {
        let count = |host: &str, port| {
            let session = Session { host: host.into(), port, ..Session::default() };
            let mut config = Config { sessions: vec![session], ..Config::default() };
            config.add_local_session();
            config.sessions.len()
        };
        assert_eq!(count("localhost", None), 1);
        assert_eq!(count("127.0.0.1", Some(22)), 1);
        // Such as a tunnel to another machine.
        assert_eq!(count("localhost", Some(2222)), 2);
        assert_eq!(count("web", None), 2);
    }
}
