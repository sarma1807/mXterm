//! File access over SFTP.
//!
//! Requests run on one background thread, started when the first file panel
//! opens. The interface awaits the results on its own thread.

mod transfer;

use std::cmp::Reverse;
use std::ffi::OsString;
use std::fmt;
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use futures_util::{StreamExt, TryStreamExt, stream};
use openssh_sftp_client::error::SftpErrorKind;
use openssh_sftp_client::metadata::MetaData;
use openssh_sftp_client::{Error as SftpError, Sftp, SftpOptions};
use tokio::io::AsyncReadExt;
use tokio::net::unix::pipe;
use tokio::runtime::Handle;

pub use transfer::{Progress, Source};

/// Small requests sent without waiting for the answers to earlier ones, so that many of
/// them do not each take the time of a round trip.
const PARALLEL: usize = 32;

/// Enough for any login message that explains a failure.
const MAX_ERROR_OUTPUT: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Folder,
    File,
    /// A symbolic link to a folder; anything else a link can lead to is `File`.
    FolderLink,
    /// A device, socket or pipe, which cannot be transferred.
    Special,
}

impl Kind {
    pub fn is_folder(self) -> bool {
        matches!(self, Self::Folder | Self::FolderLink)
    }
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: OsString,
    pub kind: Kind,
    pub size: u64,
    /// Seconds since 1970.
    pub modified: Option<i64>,
}

#[derive(Debug)]
pub enum Error {
    Cancelled,
    Server(String),
    Local(PathBuf, io::Error),
    /// The connection is gone; every further request will fail too.
    Disconnected(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => f.write_str("Cancelled"),
            Self::Server(why) | Self::Disconnected(why) => f.write_str(why),
            Self::Local(path, error) => write!(f, "{}: {error}", path.display()),
        }
    }
}

impl From<SftpError> for Error {
    fn from(error: SftpError) -> Self {
        match error {
            SftpError::SftpError(kind, message) => Self::Server(match kind {
                SftpErrorKind::NoSuchFile => "No such file or folder".to_owned(),
                SftpErrorKind::PermDenied => "Permission denied".to_owned(),
                SftpErrorKind::OpUnsupported => "The server does not support this".to_owned(),
                _ => format!("The server reported: {message}"),
            }),
            other => Self::Disconnected(format!("The file connection was lost ({other})")),
        }
    }
}

/// An SFTP connection. It closes when the last clone is dropped.
#[derive(Clone)]
pub struct Client {
    sftp: Arc<Sftp>,
}

impl Client {
    /// Starts `command`, which must speak SFTP on its standard input and output.
    pub async fn connect(mut command: Command) -> Result<Self, Error> {
        run(async move {
            let failed = |error: io::Error| Error::Disconnected(error.to_string());
            command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
            let mut child = command.spawn().map_err(failed)?;
            let input = OwnedFd::from(child.stdin.take().expect("piped"));
            let output = OwnedFd::from(child.stdout.take().expect("piped"));
            let errors = OwnedFd::from(child.stderr.take().expect("piped"));
            let messages = collect_errors(errors).map_err(failed)?;
            let reaper = tokio::task::spawn_blocking(move || wait(child));

            let input = pipe::Sender::from_owned_fd(input).map_err(failed)?;
            let output = pipe::Receiver::from_owned_fd(output).map_err(failed)?;
            match Sftp::new(input, output, SftpOptions::new()).await {
                Ok(sftp) => Ok(Self { sftp: Arc::new(sftp) }),
                Err(error) => {
                    // The reason is in what `ssh` printed, once it has ended.
                    let _ = tokio::time::timeout(Duration::from_secs(2), reaper).await;
                    let text = messages.lock().expect("no panics").clone();
                    let text = String::from_utf8_lossy(&text).trim().replace('\r', "");
                    Err(match text.is_empty() {
                        true => Error::from(error),
                        false => Error::Disconnected(text),
                    })
                }
            }
        })
        .await
    }

    /// The folder a new connection starts in.
    pub async fn home(&self) -> Result<PathBuf, Error> {
        self.resolve(PathBuf::from(".")).await
    }

    /// The absolute path of an existing folder.
    pub async fn resolve(&self, path: PathBuf) -> Result<PathBuf, Error> {
        let sftp = self.sftp.clone();
        run(async move { Ok(sftp.fs().canonicalize(path).await?) }).await
    }

    /// The content of a folder: folders first, then by name.
    pub async fn list(&self, folder: PathBuf) -> Result<Vec<Entry>, Error> {
        let sftp = self.sftp.clone();
        run(async move {
            let mut entries = list(&sftp, &folder).await?;
            entries.sort_by_cached_key(order);
            Ok(entries)
        })
        .await
    }

    pub async fn create_folder(&self, path: PathBuf) -> Result<(), Error> {
        let sftp = self.sftp.clone();
        run(async move { Ok(sftp.fs().create_dir(path).await?) }).await
    }

    /// Fails if `to` exists: the server might otherwise replace it silently.
    pub async fn rename(&self, from: PathBuf, to: PathBuf) -> Result<(), Error> {
        let sftp = self.sftp.clone();
        run(async move {
            let mut fs = sftp.fs();
            if exists(&sftp, &to).await? {
                return Err(Error::Server("That name is already in use".to_owned()));
            }
            Ok(fs.rename(from, to).await?)
        })
        .await
    }

    /// Deletes files, links, and folders with everything in them.
    pub async fn delete(&self, paths: Vec<(PathBuf, Kind)>) -> Result<(), Error> {
        let sftp = self.sftp.clone();
        run(async move { delete(&sftp, paths).await }).await
    }

    /// Which of `names` already exist in `folder`.
    pub async fn existing(
        &self,
        folder: PathBuf,
        names: Vec<OsString>,
    ) -> Result<Vec<OsString>, Error> {
        let sftp = self.sftp.clone();
        run(async move {
            let (sftp, folder) = (&sftp, &folder);
            stream::iter(names)
                .map(async |name| Ok(exists(sftp, &folder.join(&name)).await?.then_some(name)))
                .buffered(PARALLEL)
                .try_filter_map(async |name| Ok(name))
                .try_collect()
                .await
        })
        .await
    }

    pub async fn download(
        &self,
        sources: Vec<Source>,
        folder: PathBuf,
        progress: Arc<Progress>,
    ) -> Result<(), Error> {
        let sftp = self.sftp.clone();
        run(async move { transfer::download(&sftp, sources, &folder, &progress).await }).await
    }

    pub async fn upload(
        &self,
        sources: Vec<PathBuf>,
        folder: PathBuf,
        progress: Arc<Progress>,
    ) -> Result<(), Error> {
        let sftp = self.sftp.clone();
        run(async move { transfer::upload(&sftp, sources, &folder, &progress).await }).await
    }
}

/// Runs a task on the SFTP thread and waits for it from any other thread.
async fn run<T: Send + 'static>(
    task: impl Future<Output = Result<T, Error>> + Send + 'static,
) -> Result<T, Error> {
    match runtime().spawn(task).await {
        Ok(result) => result,
        Err(error) => Err(Error::Disconnected(error.to_string())),
    }
}

fn runtime() -> &'static Handle {
    static RUNTIME: OnceLock<Handle> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            // For local file access and waiting for `ssh` to end.
            .thread_keep_alive(Duration::from_secs(5))
            .build()
            .expect("the kernel provides epoll");
        let handle = runtime.handle().clone();
        std::thread::Builder::new()
            .name("sftp".to_owned())
            .spawn(move || runtime.block_on(std::future::pending::<()>()))
            .expect("a thread can be started");
        handle
    })
}

fn wait(mut child: Child) {
    let _ = child.wait();
}

/// Keeps the start of what `ssh` prints, and keeps reading so it never blocks.
fn collect_errors(errors: OwnedFd) -> io::Result<Arc<Mutex<Vec<u8>>>> {
    let mut errors = pipe::Receiver::from_owned_fd(errors)?;
    let collected = Arc::new(Mutex::new(Vec::new()));
    let target = collected.clone();
    tokio::spawn(async move {
        let mut buffer = [0; 1024];
        while let Ok(count @ 1..) = errors.read(&mut buffer).await {
            let mut target = target.lock().expect("no panics");
            let space = MAX_ERROR_OUTPUT.saturating_sub(target.len());
            target.extend_from_slice(&buffer[..count.min(space)]);
        }
    });
    Ok(collected)
}

async fn list(sftp: &Sftp, folder: &Path) -> Result<Vec<Entry>, Error> {
    let mut reader = Box::pin(sftp.fs().open_dir(folder).await?.read_dir());
    let mut items = Vec::new();
    while let Some(item) = reader.next().await {
        let item = item?;
        let name = item.filename().as_os_str();
        if is_safe_name(name.as_bytes()) {
            items.push((name.to_owned(), item.metadata()));
        }
    }
    let entries = stream::iter(items).map(async |(name, metadata)| {
        let is_link = metadata.file_type().is_some_and(|kind| kind.is_symlink());
        let target = if is_link { sftp.fs().metadata(folder.join(&name)).await.ok() } else { None };
        entry(name, target.unwrap_or(metadata), is_link)
    });
    Ok(entries.buffered(PARALLEL).collect().await)
}

/// `metadata` is that of the target if it is a link that leads somewhere.
fn entry(name: OsString, metadata: MetaData, is_link: bool) -> Entry {
    let kind = match metadata.file_type() {
        Some(kind) if kind.is_dir() && is_link => Kind::FolderLink,
        Some(kind) if kind.is_dir() => Kind::Folder,
        // A link that is still a link here leads nowhere.
        Some(kind) if kind.is_file() || kind.is_symlink() => Kind::File,
        Some(_) => Kind::Special,
        None => Kind::File,
    };
    Entry {
        name,
        kind,
        size: metadata.len().unwrap_or(0),
        modified: metadata.modified().map(|time| time.into_raw().into()),
    }
}

/// Names come from the server. One like `../.bashrc` would let it write outside
/// the folder chosen for a download.
fn is_safe_name(name: &[u8]) -> bool {
    !matches!(name, b"" | b"." | b"..") && !name.contains(&b'/') && !name.contains(&0)
}

/// Folders first, then by name.
fn order(entry: &Entry) -> impl Ord + use<> {
    let name = entry.name.to_string_lossy().to_lowercase();
    (Reverse(entry.kind.is_folder()), name, entry.name.clone())
}

async fn exists(sftp: &Sftp, path: &Path) -> Result<bool, Error> {
    match sftp.fs().symlink_metadata(path).await {
        Ok(_) => Ok(true),
        Err(SftpError::SftpError(SftpErrorKind::NoSuchFile, _)) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// What is in the folders is listed first, so that nothing is deleted if that fails.
async fn delete(sftp: &Sftp, paths: Vec<(PathBuf, Kind)>) -> Result<(), Error> {
    let mut files = Vec::new();
    // Each one comes before those in it.
    let mut folders = Vec::new();
    let mut pending = paths;
    while let Some((path, kind)) = pending.pop() {
        if kind == Kind::Folder {
            let content = list(sftp, &path).await?;
            pending.extend(content.into_iter().map(|entry| (path.join(entry.name), entry.kind)));
            folders.push(path);
        } else {
            // Links are removed themselves, never what they lead to.
            files.push(path);
        }
    }
    let remove = async |path: PathBuf| sftp.fs().remove_file(path).await;
    stream::iter(files).map(Ok).try_for_each_concurrent(PARALLEL, remove).await?;
    for path in folders.into_iter().rev() {
        sftp.fs().remove_dir(path).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
