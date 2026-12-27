//! Saved passwords, in an encrypted file whose key is in the desktop keyring.

mod format;
mod keyring;

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::{fmt, fs, io};

use zeroize::Zeroizing;

use crate::config::write_private;
use format::Entry;

type Key = Zeroizing<[u8; 32]>;

#[derive(Debug)]
pub enum Error {
    /// The file exists but its key does not. The file is kept.
    KeyMissing,
    Keyring(String),
    Damaged(&'static str),
    Io(io::Error),
    Busy,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeyMissing => f.write_str(
                "The key for your saved passwords is not available in the desktop keyring. \
                 The keyring may be locked, or may have been reset. If the key is lost, delete \
                 all saved passwords from the main menu and enter them again.",
            ),
            Self::Keyring(why) => write!(f, "The desktop keyring could not be used: {why}"),
            Self::Damaged(why) => write!(f, "The password file was left untouched: {why}"),
            Self::Io(error) => write!(f, "The password file could not be accessed: {error}"),
            Self::Busy => f.write_str("Another password is being saved. Try again."),
        }
    }
}

pub struct Vault {
    path: PathBuf,
    creating_key: Cell<bool>,
}

impl Vault {
    pub fn new(path: PathBuf) -> Self {
        Self { path, creating_key: Cell::new(false) }
    }

    /// Whether any password was ever saved; needs no key.
    pub fn exists(&self) -> bool {
        self.path.exists()
    }

    /// The password saved under `id`, if it was saved for `binding`.
    pub async fn password(
        &self,
        id: &str,
        binding: &str,
    ) -> Result<Option<Zeroizing<String>>, Error> {
        if !self.exists() {
            return Ok(None);
        }
        let key = keyring::load().await?.ok_or(Error::KeyMissing)?;
        let entries = read(&self.path, &key)?;
        Ok(entries
            .into_iter()
            .find(|entry| entry.id == id && entry.binding == binding)
            .map(|entry| entry.password))
    }

    pub async fn save(
        &self,
        id: &str,
        binding: &str,
        password: Zeroizing<String>,
    ) -> Result<(), Error> {
        let key = self.key_for_writing().await?;
        // Nothing below waits, so concurrent changes cannot interleave.
        let mut entries = read(&self.path, &key)?;
        entries.retain(|entry| entry.id != id);
        entries.push(Entry { id: id.to_owned(), binding: binding.to_owned(), password });
        write(&self.path, &key, &entries)
    }

    pub async fn remove(&self, id: &str) -> Result<(), Error> {
        if !self.exists() {
            return Ok(());
        }
        let key = keyring::load().await?.ok_or(Error::KeyMissing)?;
        let mut entries = read(&self.path, &key)?;
        let count = entries.len();
        entries.retain(|entry| entry.id != id);
        if entries.len() == count { Ok(()) } else { write(&self.path, &key, &entries) }
    }

    /// Works without the key, because it is also the way out when that is lost.
    pub async fn remove_all(&self) -> Result<(), Error> {
        match fs::remove_file(&self.path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(Error::Io(error)),
            _ => {}
        }
        keyring::remove().await
    }

    async fn key_for_writing(&self) -> Result<Key, Error> {
        if let Some(key) = keyring::load().await? {
            return Ok(key);
        }
        // A new key would make an existing file unreadable for good.
        if self.exists() {
            return Err(Error::KeyMissing);
        }
        if self.creating_key.replace(true) {
            return Err(Error::Busy);
        }
        let key = Zeroizing::new(crate::random::bytes());
        let stored = keyring::store(&key).await;
        self.creating_key.set(false);
        stored.map(|()| key)
    }
}

fn read(path: &Path, key: &Key) -> Result<Vec<Entry>, Error> {
    match fs::read(path) {
        Ok(bytes) => format::open(&bytes, key).map_err(Error::Damaged),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(Error::Io(error)),
    }
}

fn write(path: &Path, key: &Key, entries: &[Entry]) -> Result<(), Error> {
    write_private(path, &format::seal(entries, key)).map_err(Error::Io)
}
