//! Copies files and folders between this computer and the server.
//!
//! Several blocks are requested at once, so speed does not suffer from network
//! latency, and never more than that, so memory use does not depend on size.

use std::ffi::OsString;
use std::io::SeekFrom;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures_util::StreamExt;
use futures_util::stream::{FuturesOrdered, FuturesUnordered};
use openssh_sftp_client::Sftp;
use openssh_sftp_client::file::File as RemoteFile;
use openssh_sftp_client::metadata::Permissions;
use tokio::fs::File as LocalFile;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::sync::watch;

use super::{Error, Kind, exists, list};

const BLOCK: usize = 128 * 1024;
/// Blocks in flight: 4 MiB, enough for 80 MB/s at 50 ms of latency.
const DEPTH: usize = 32;

/// Shared between a running transfer and the interface that shows it.
pub struct Progress {
    total: AtomicU64,
    done: AtomicU64,
    /// Files left out because they are neither files nor folders, or because
    /// following a link could loop.
    skipped: AtomicU64,
    current: Mutex<String>,
    cancelled: watch::Sender<bool>,
}

impl Progress {
    pub fn new() -> Self {
        Self {
            total: AtomicU64::new(0),
            done: AtomicU64::new(0),
            skipped: AtomicU64::new(0),
            current: Mutex::default(),
            cancelled: watch::Sender::new(false),
        }
    }

    /// Bytes copied, and bytes in total once they have been counted.
    pub fn bytes(&self) -> (u64, u64) {
        (self.done.load(Ordering::Relaxed), self.total.load(Ordering::Relaxed))
    }

    pub fn skipped(&self) -> u64 {
        self.skipped.load(Ordering::Relaxed)
    }

    pub fn current(&self) -> String {
        self.current.lock().expect("no panics").clone()
    }

    pub fn cancel(&self) {
        self.cancelled.send_replace(true);
    }

    fn start_file(&self, path: &Path) {
        let name = path.file_name().unwrap_or(path.as_os_str());
        *self.current.lock().expect("no panics") = name.to_string_lossy().into_owned();
    }

    fn advance(&self, bytes: usize) {
        self.done.fetch_add(bytes as u64, Ordering::Relaxed);
    }

    fn skip(&self) {
        self.skipped.fetch_add(1, Ordering::Relaxed);
    }

    /// Runs `work`, abandoning it at once when the user cancels.
    async fn unless_cancelled<T>(
        &self,
        work: impl Future<Output = Result<T, Error>>,
    ) -> Result<T, Error> {
        let mut cancelled = self.cancelled.subscribe();
        tokio::select! {
            biased;
            _ = cancelled.wait_for(|cancelled| *cancelled) => Err(Error::Cancelled),
            result = work => result,
        }
    }
}

/// Something on the server to download.
pub struct Source {
    pub folder: PathBuf,
    pub name: OsString,
    pub kind: Kind,
    pub size: u64,
}

/// One thing to create, in order: folders come before their content.
enum Step {
    Folder(PathBuf),
    File { from: PathBuf, to: PathBuf },
}

pub(super) async fn download(
    sftp: &Sftp,
    sources: Vec<Source>,
    folder: &Path,
    progress: &Progress,
) -> Result<(), Error> {
    let steps = progress.unless_cancelled(plan_download(sftp, sources, folder, progress)).await?;
    for step in steps {
        match step {
            Step::Folder(path) => match tokio::fs::create_dir(&path).await {
                Err(_) if path.is_dir() => {}
                result => result.map_err(|error| Error::Local(path, error))?,
            },
            Step::File { from, to } => {
                progress.start_file(&from);
                // Written under another name, so that an interrupted download
                // never looks like a finished file or damages an existing one.
                let mut partial = to.clone().into_os_string();
                partial.push(".part");
                let partial = PathBuf::from(partial);
                let copy = download_file(sftp, &from, &partial, progress);
                let copied = match progress.unless_cancelled(copy).await {
                    Ok(()) => tokio::fs::rename(&partial, &to)
                        .await
                        .map_err(|error| Error::Local(to, error)),
                    Err(error) => Err(error),
                };
                if let Err(error) = copied {
                    let _ = tokio::fs::remove_file(&partial).await;
                    return Err(error);
                }
            }
        }
    }
    Ok(())
}

async fn plan_download(
    sftp: &Sftp,
    sources: Vec<Source>,
    folder: &Path,
    progress: &Progress,
) -> Result<Vec<Step>, Error> {
    let mut steps = Vec::new();
    // The flag marks what the user picked: links to folders are followed there,
    // but not deeper down, where they could lead in circles.
    let mut pending: Vec<(PathBuf, PathBuf, Kind, u64, bool)> = sources
        .into_iter()
        .map(|s| (s.folder.join(&s.name), folder.join(&s.name), s.kind, s.size, true))
        .collect();
    while let Some((from, to, kind, size, picked)) = pending.pop() {
        match kind {
            Kind::File => {
                progress.total.fetch_add(size, Ordering::Relaxed);
                steps.push(Step::File { from, to });
            }
            Kind::Folder | Kind::FolderLink if picked || kind == Kind::Folder => {
                for entry in list(sftp, &from).await? {
                    let (from, to) = (from.join(&entry.name), to.join(&entry.name));
                    pending.push((from, to, entry.kind, entry.size, false));
                }
                steps.push(Step::Folder(to));
            }
            _ => progress.skip(),
        }
    }
    Ok(steps)
}

async fn download_file(
    sftp: &Sftp,
    from: &Path,
    to: &Path,
    progress: &Progress,
) -> Result<(), Error> {
    let failed = |error| Error::Local(to.to_owned(), error);
    let mut remote = sftp.open(from).await?;
    let metadata = remote.metadata().await?;
    // The usual umask still applies on top of the original permissions.
    let mode = metadata.permissions().map_or(0o666, |p| p.as_raw().bits() & 0o777);
    let mut local = tokio::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        // Always writable by its owner while it is being written.
        .mode(mode | 0o200)
        .open(to)
        .await
        .map_err(failed)?;

    // One block beyond the reported size finds the real end, which may differ:
    // files can grow, and some report no size at all.
    let blocks = metadata.len().unwrap_or(0).div_ceil(BLOCK as u64) + 1;
    let depth = usize::try_from(blocks).unwrap_or(DEPTH).min(DEPTH);
    let mut offset = 0;
    let mut reads = FuturesOrdered::new();
    loop {
        while reads.len() < depth {
            reads.push_back(read_block(remote.clone(), offset));
            offset += BLOCK as u64;
        }
        let block = reads.next().await.expect("depth is at least one")?;
        local.write_all(&block).await.map_err(failed)?;
        progress.advance(block.len());
        if block.len() < BLOCK {
            break;
        }
    }
    drop(reads);
    local.flush().await.map_err(failed)?;
    if mode & 0o200 == 0 {
        let permissions = std::fs::Permissions::from_mode(mode);
        local.set_permissions(permissions).await.map_err(failed)?;
    }
    remote.close().await?;
    Ok(())
}

/// A full block, or less only at the end of the file.
async fn read_block(mut file: RemoteFile, offset: u64) -> Result<Vec<u8>, Error> {
    seek(&mut file, offset).await?;
    let mut block = Vec::new();
    // Servers may return less than asked for.
    while block.len() < BLOCK {
        let wanted = (BLOCK - block.len()) as u32;
        match file.read(wanted, Default::default()).await? {
            Some(data) if block.is_empty() && data.len() == BLOCK => return Ok(data.into()),
            Some(data) => block.extend_from_slice(&data),
            None => break,
        }
    }
    Ok(block)
}

pub(super) async fn upload(
    sftp: &Sftp,
    sources: Vec<PathBuf>,
    folder: &Path,
    progress: &Progress,
) -> Result<(), Error> {
    let steps = progress.unless_cancelled(plan_upload(sources, folder, progress)).await?;
    for step in steps {
        match step {
            Step::Folder(path) => {
                let create = async {
                    let mut fs = sftp.fs();
                    match fs.create_dir(&path).await {
                        Err(error) => match fs.metadata(&path).await {
                            Ok(found) if found.file_type().is_some_and(|k| k.is_dir()) => Ok(()),
                            _ => Err(error.into()),
                        },
                        Ok(()) => Ok(()),
                    }
                };
                progress.unless_cancelled(create).await?;
            }
            Step::File { from, to } => {
                progress.start_file(&from);
                let is_new = !progress.unless_cancelled(exists(sftp, &to)).await?;
                let copy = upload_file(sftp, &from, &to, is_new, progress);
                if let Err(error) = progress.unless_cancelled(copy).await {
                    if is_new {
                        // Best effort: the connection may be what failed.
                        let remove = async { sftp.fs().remove_file(&to).await };
                        let _ = tokio::time::timeout(Duration::from_secs(3), remove).await;
                    }
                    return Err(error);
                }
            }
        }
    }
    Ok(())
}

async fn plan_upload(
    sources: Vec<PathBuf>,
    folder: &Path,
    progress: &Progress,
) -> Result<Vec<Step>, Error> {
    let mut steps = Vec::new();
    let mut pending: Vec<(PathBuf, PathBuf, bool)> = sources
        .into_iter()
        .filter_map(|path| {
            let to = folder.join(path.file_name()?);
            Some((path, to, true))
        })
        .collect();
    while let Some((from, to, picked)) = pending.pop() {
        let failed = |error| Error::Local(from.clone(), error);
        let metadata = tokio::fs::metadata(&from).await.map_err(failed)?;
        let is_link = tokio::fs::symlink_metadata(&from).await.map_err(failed)?.is_symlink();
        if metadata.is_file() {
            progress.total.fetch_add(metadata.size(), Ordering::Relaxed);
            steps.push(Step::File { from, to });
        } else if metadata.is_dir() && (picked || !is_link) {
            let mut entries = tokio::fs::read_dir(&from).await.map_err(failed)?;
            while let Some(entry) = entries.next_entry().await.map_err(failed)? {
                pending.push((entry.path(), to.join(entry.file_name()), false));
            }
            steps.push(Step::Folder(to));
        } else {
            // Reading a named pipe, for one, would wait forever.
            progress.skip();
        }
    }
    Ok(steps)
}

async fn upload_file(
    sftp: &Sftp,
    from: &Path,
    to: &Path,
    is_new: bool,
    progress: &Progress,
) -> Result<(), Error> {
    let failed = |error| Error::Local(from.to_owned(), error);
    let mut local = LocalFile::open(from).await.map_err(failed)?;
    let mut remote = sftp.options().write(true).create(true).truncate(true).open(to).await?;
    let mut offset = 0;
    let mut writes = FuturesUnordered::new();
    loop {
        let mut block = Vec::with_capacity(BLOCK);
        let count =
            (&mut local).take(BLOCK as u64).read_to_end(&mut block).await.map_err(failed)?;
        if count == 0 {
            break;
        }
        if writes.len() == DEPTH {
            progress.advance(writes.next().await.expect("not empty")?);
        }
        writes.push(write_block(remote.clone(), offset, block));
        offset += count as u64;
    }
    while let Some(written) = writes.next().await {
        progress.advance(written?);
    }
    if is_new {
        let mode = local.metadata().await.map_err(failed)?.mode() & 0o777;
        // Not every server allows this, and the content has arrived.
        let _ = remote.set_permissions(permissions(mode)).await;
    }
    remote.close().await?;
    Ok(())
}

async fn write_block(mut file: RemoteFile, offset: u64, block: Vec<u8>) -> Result<usize, Error> {
    seek(&mut file, offset).await?;
    file.write_all(&block).await?;
    Ok(block.len())
}

/// Only sets where the next request starts; nothing is sent.
async fn seek(file: &mut RemoteFile, offset: u64) -> Result<(), Error> {
    let moved = file.seek(SeekFrom::Start(offset)).await;
    moved.map(drop).map_err(|error| Error::Server(error.to_string()))
}

fn permissions(mode: u32) -> Permissions {
    let mut permissions = Permissions::new();
    permissions
        .set_read_by_owner(mode & 0o400 != 0)
        .set_write_by_owner(mode & 0o200 != 0)
        .set_execute_by_owner(mode & 0o100 != 0)
        .set_read_by_group(mode & 0o040 != 0)
        .set_write_by_group(mode & 0o020 != 0)
        .set_execute_by_group(mode & 0o010 != 0)
        .set_read_by_other(mode & 0o004 != 0)
        .set_write_by_other(mode & 0o002 != 0)
        .set_execute_by_other(mode & 0o001 != 0);
    permissions
}
