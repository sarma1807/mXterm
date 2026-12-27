use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::{Config, FORMAT_VERSION};
use crate::app_info::APP_ID;

/// Named after the permanent application ID, so a renamed build keeps its data.
/// Follows the XDG rule that a relative `XDG_CONFIG_HOME` is ignored.
pub fn directory() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| {
            let home = std::env::var_os("HOME").unwrap_or_else(|| "/".into());
            Path::new(&home).join(".config")
        })
        .join(APP_ID)
}

/// The loaded configuration and the file it belongs to.
pub struct Store {
    path: PathBuf,
    config: Config,
    /// Set when the existing file could not be understood. Saving is then
    /// refused, so a damaged or newer file is never overwritten.
    problem: Option<String>,
    /// The older format of the file on disk, to back it up before replacing it.
    upgraded_from: Option<u32>,
}

impl Store {
    pub fn load(path: PathBuf) -> Self {
        let (config, problem) = match fs::read_to_string(&path) {
            Ok(text) => match parse(&text) {
                Ok(config) => (config, None),
                Err(why) => (Config::default(), Some(why)),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => (Config::default(), None),
            Err(error) => (Config::default(), Some(error.to_string())),
        };
        let problem = problem.map(|why| {
            format!("{} was left untouched and changes will not be saved: {why}", path.display())
        });
        let mut store = Self { path, config, problem, upgraded_from: None };
        if store.config.version < FORMAT_VERSION {
            // So far, newer formats only add to older ones.
            store.upgraded_from = Some(store.config.version);
            store.config.version = FORMAT_VERSION;
            store.config.tidy_folders();
        }
        store
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Applies a change and saves it. The change stays in effect for this run
    /// even if saving fails.
    pub fn update(&mut self, change: impl FnOnce(&mut Config)) -> Result<(), String> {
        let mut config = self.config.clone();
        change(&mut config);
        if config == self.config {
            return Ok(());
        }
        self.config = config;
        if let Some(problem) = &self.problem {
            return Err(problem.clone());
        }
        if let Some(version) = self.upgraded_from {
            let mut backup = self.path.clone().into_os_string();
            backup.push(format!(".v{version}.bak"));
            fs::read(&self.path)
                .and_then(|old| write_private(Path::new(&backup), &old))
                .map_err(|error| format!("Could not back up the old settings: {error}"))?;
            self.upgraded_from = None;
        }
        let text = toml::to_string_pretty(&self.config).map_err(|error| error.to_string())?;
        write_private(&self.path, text.as_bytes())
            .map_err(|error| format!("Could not save {}: {error}", self.path.display()))
    }
}

fn parse(text: &str) -> Result<Config, String> {
    #[derive(Deserialize)]
    struct Header {
        version: u32,
    }
    let header: Header = toml::from_str(text).map_err(|error| error.to_string())?;
    if !(1..=FORMAT_VERSION).contains(&header.version) {
        return Err(format!(
            "it uses format {}, but this version of the app understands formats 1 to {FORMAT_VERSION}",
            header.version
        ));
    }
    toml::from_str(text).map_err(|error| error.to_string())
}

/// Replaces a file atomically, readable only by its owner. A crash leaves
/// either the old or the new content, never a mixture.
pub fn write_private(path: &Path, content: &[u8]) -> io::Result<()> {
    let directory = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::DirBuilder::new().recursive(true).mode(0o700).create(directory)?;

    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".new");
    let temporary = PathBuf::from(temporary);
    // Left over from a crash; only one process of this app runs at a time.
    match fs::remove_file(&temporary) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&temporary)?;
    let written = file.write_all(content).and_then(|()| file.sync_all());
    if let Err(error) = written.and_then(|()| fs::rename(&temporary, path)) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    File::open(directory)?.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Theme;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn saves_and_reloads_privately() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("new/config.toml");
        let mut store = Store::load(path.clone());
        assert!(store.problem().is_none());
        store.update(|config| config.settings.theme = Theme::Dark).unwrap();

        assert_eq!(Store::load(path.clone()).config(), store.config());
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(path.parent().unwrap()), 0o700);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn never_overwrites_a_file_it_cannot_read() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("config.toml");
        for text in [
            "version = 4\nsettings = 5\n",
            "version = 0\n",
            "settings = [broken",
            "[settings]\ntheme = \"dark\"\n",
            "version = 1\n[settings]\ntheme = \"pink\"\n",
        ] {
            fs::write(&path, text).unwrap();
            let mut store = Store::load(path.clone());
            assert!(store.problem().is_some(), "{text}");
            assert!(store.update(|config| config.settings.scrollback_lines = 5).is_err());
            assert_eq!(store.config().settings.scrollback_lines, 5);
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
    }

    #[test]
    fn missing_settings_get_defaults() {
        assert_eq!(parse("version = 3").unwrap(), Config::default());
    }

    #[test]
    fn an_older_file_is_upgraded_and_backed_up_once() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("config.toml");
        let backup = folder.path().join("config.toml.v1.bak");
        let old =
            "version = 1\n[[sessions]]\nid = \"a\"\nname = \"n\"\nhost = \"h\"\nfolder = \"A/B\"\n";
        fs::write(&path, old).unwrap();
        let mut store = Store::load(path.clone());
        assert_eq!(store.config().folders, ["A", "A/B"]);
        // Only looking at it changes nothing.
        assert_eq!(fs::read_to_string(&path).unwrap(), old);
        assert!(!backup.exists());

        store.update(|config| config.settings.theme = Theme::Dark).unwrap();
        store.update(|config| config.settings.theme = Theme::Light).unwrap();
        assert_eq!(fs::read_to_string(&backup).unwrap(), old);
        let reloaded = Store::load(path);
        assert_eq!(reloaded.config(), store.config());
        assert_eq!(reloaded.config().sessions[0].host, "h");
    }
}
