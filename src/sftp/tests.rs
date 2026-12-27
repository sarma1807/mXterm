//! Runs against Rocky's own SFTP server, connected through pipes.

use std::fs;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{PermissionsExt, symlink};

use super::*;

fn test(run: impl AsyncFnOnce(Client, &Path)) {
    let folder = tempfile::tempdir().unwrap();
    let context = gtk::glib::MainContext::new();
    context
        .with_thread_default(|| {
            context.block_on(async {
                let command = Command::new("/usr/libexec/openssh/sftp-server");
                let client = Client::connect(command).await.unwrap();
                run(client, folder.path()).await;
            });
        })
        .unwrap();
}

fn source(folder: &Path, name: &str, kind: Kind) -> Source {
    Source { folder: folder.to_owned(), name: name.into(), kind, size: 0 }
}

/// Not a multiple of the block size, and different in every block.
fn content(length: usize) -> Vec<u8> {
    (0..length).map(|i| (i / 251 + i) as u8).collect()
}

#[test]
fn names_from_the_server_cannot_leave_the_folder() {
    for name in ["", ".", "..", "/etc/passwd", "../x", "a/b", "a\0b"] {
        assert!(!is_safe_name(name.as_bytes()), "{name:?}");
    }
    for name in ["a", "...", ".bashrc", "a b", "-rf", "a\nb"] {
        assert!(is_safe_name(name.as_bytes()), "{name:?}");
    }
}

#[test]
fn lists_folders_first_and_any_name() {
    test(async |client, folder| {
        let odd = OsString::from_vec(b"odd \xff\n".to_vec());
        fs::write(folder.join("b.txt"), "12345").unwrap();
        fs::write(folder.join("A.txt"), "").unwrap();
        fs::write(folder.join(&odd), "").unwrap();
        fs::create_dir(folder.join("z")).unwrap();
        symlink("z", folder.join("link")).unwrap();
        symlink("nowhere", folder.join("broken")).unwrap();
        rustix::fs::mkfifoat(rustix::fs::CWD, folder.join("pipe"), 0o600.into()).unwrap();
        let entries = client.list(folder.to_owned()).await.unwrap();
        let found: Vec<_> = entries.iter().map(|e| (e.name.clone(), e.kind)).collect();
        let expected = [
            ("link".into(), Kind::FolderLink),
            ("z".into(), Kind::Folder),
            ("A.txt".into(), Kind::File),
            ("b.txt".into(), Kind::File),
            ("broken".into(), Kind::File),
            (odd.clone(), Kind::File),
            ("pipe".into(), Kind::Special),
        ];
        assert_eq!(found, expected);
        assert_eq!(entries[3].size, 5);
        assert!(entries[3].modified.unwrap() > 1_700_000_000);

        client.rename(folder.join(&odd), folder.join("plain")).await.unwrap();
        assert!(folder.join("plain").exists());
    });
}

#[test]
fn copies_folders_both_ways() {
    test(async |client, folder| {
        let local = folder.join("local");
        fs::create_dir_all(local.join("tree/empty")).unwrap();
        for (name, size) in [("none", 0), ("one", BLOCK_SIZE), ("big", 9_000_001), ("tiny", 7)] {
            fs::write(local.join("tree").join(name), content(size)).unwrap();
        }
        fs::set_permissions(local.join("tree/tiny"), fs::Permissions::from_mode(0o500)).unwrap();
        symlink("..", local.join("tree/loop")).unwrap();
        rustix::fs::mkfifoat(rustix::fs::CWD, local.join("tree/pipe"), 0o600.into()).unwrap();
        let (remote, back) = (folder.join("remote"), folder.join("back"));
        fs::create_dir(&remote).unwrap();
        fs::create_dir(&back).unwrap();

        let up = Arc::new(Progress::new());
        client.upload(vec![local.join("tree")], remote.clone(), up.clone()).await.unwrap();
        assert_eq!(up.bytes(), (up.bytes().1, (9_000_001 + BLOCK_SIZE + 7) as u64));
        assert_eq!(up.skipped(), 2, "the looping link and the pipe");

        let down = Arc::new(Progress::new());
        let tree = vec![source(&remote, "tree", Kind::Folder)];
        client.download(tree, back.clone(), down.clone()).await.unwrap();
        assert_eq!(down.bytes(), up.bytes());
        for name in ["none", "one", "big", "tiny"] {
            let original = fs::read(local.join("tree").join(name)).unwrap();
            assert!(fs::read(back.join("tree").join(name)).unwrap() == original, "{name}");
        }
        let mode = fs::metadata(back.join("tree/tiny")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o500);
        assert!(back.join("tree/empty").is_dir());
        assert_eq!(fs::read_dir(back.join("tree")).unwrap().count(), 5, "no partial files");
    });
}

const BLOCK_SIZE: usize = 128 * 1024;

#[test]
fn downloads_files_that_report_no_size() {
    test(async |client, folder| {
        let version = vec![source(Path::new("/proc"), "version", Kind::File)];
        client.download(version, folder.to_owned(), Arc::new(Progress::new())).await.unwrap();
        assert_eq!(fs::read(folder.join("version")).unwrap(), fs::read("/proc/version").unwrap());
    });
}

#[test]
fn a_failed_or_cancelled_download_keeps_the_existing_file() {
    test(async |client, folder| {
        fs::create_dir(folder.join("to")).unwrap();
        fs::write(folder.join("to/file"), "precious").unwrap();
        let progress = Arc::new(Progress::new());
        let missing = vec![source(folder, "file", Kind::File)];
        let result = client.download(missing, folder.join("to"), progress).await;
        assert!(matches!(result, Err(Error::Server(_))), "{result:?}");

        fs::write(folder.join("file"), content(5_000_000)).unwrap();
        let progress = Arc::new(Progress::new());
        progress.cancel();
        let file = vec![source(folder, "file", Kind::File)];
        let result = client.download(file, folder.join("to"), progress).await;
        assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
        assert_eq!(fs::read(folder.join("to/file")).unwrap(), b"precious");
        assert_eq!(fs::read_dir(folder.join("to")).unwrap().count(), 1);
    });
}

#[test]
fn deletes_links_but_not_their_targets() {
    test(async |client, folder| {
        fs::create_dir_all(folder.join("gone/deep/deeper")).unwrap();
        fs::write(folder.join("gone/deep/file"), "x").unwrap();
        fs::create_dir(folder.join("kept")).unwrap();
        fs::write(folder.join("kept/file"), "x").unwrap();
        symlink("../kept", folder.join("gone/link")).unwrap();
        symlink("kept", folder.join("link")).unwrap();
        let paths =
            vec![(folder.join("gone"), Kind::Folder), (folder.join("link"), Kind::FolderLink)];
        client.delete(paths).await.unwrap();
        assert_eq!(fs::read_dir(folder).unwrap().count(), 1);
        assert!(folder.join("kept/file").exists());
    });
}

/// More than are asked for at once.
#[test]
fn many_requests_at_once_keep_their_order() {
    test(async |client, folder| {
        fs::create_dir(folder.join("target")).unwrap();
        for index in 100..200 {
            symlink("target", folder.join(format!("link{index}"))).unwrap();
            fs::write(folder.join(format!("file{index}")), vec![0; index]).unwrap();
        }
        let entries = client.list(folder.to_owned()).await.unwrap();
        let found: Vec<_> =
            entries.iter().map(|e| (e.name.to_str().unwrap().to_owned(), e.kind)).collect();
        let links = (100..200).map(|index| (format!("link{index}"), Kind::FolderLink));
        let files = (100..200).map(|index| (format!("file{index}"), Kind::File));
        let expected = links.chain([("target".to_owned(), Kind::Folder)]).chain(files);
        assert_eq!(found, expected.collect::<Vec<_>>());
        assert_eq!(entries.last().unwrap().size, 199);

        let names = (150..250).map(|index| format!("file{index}").into()).collect();
        let existing = client.existing(folder.to_owned(), names).await.unwrap();
        assert_eq!(
            existing,
            (150..200).map(|i| format!("file{i}").into()).collect::<Vec<OsString>>()
        );

        let paths = entries.into_iter().map(|e| (folder.join(e.name), e.kind)).collect();
        client.delete(paths).await.unwrap();
        assert_eq!(fs::read_dir(folder).unwrap().count(), 0);
    });
}

#[test]
fn renaming_never_replaces() {
    test(async |client, folder| {
        fs::write(folder.join("a"), "a").unwrap();
        fs::write(folder.join("b"), "b").unwrap();
        assert!(client.rename(folder.join("a"), folder.join("b")).await.is_err());
        assert_eq!(fs::read(folder.join("b")).unwrap(), b"b");
        let names = vec!["a".into(), "c".into()];
        assert_eq!(client.existing(folder.to_owned(), names).await.unwrap(), ["a"]);
    });
}

#[test]
fn explains_why_it_could_not_connect() {
    let context = gtk::glib::MainContext::new();
    let result = context.with_thread_default(|| {
        let mut command = Command::new("sh");
        command.args(["-c", "echo 'Permission denied (publickey).' >&2; exit 255"]);
        context.block_on(Client::connect(command))
    });
    let error = result.unwrap().err().unwrap();
    assert_eq!(error.to_string(), "Permission denied (publickey).");
}
