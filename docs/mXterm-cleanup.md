# Cleaning up after a build

Building mXterm leaves a lot behind: about 4 GB of compiled files and about 9 GB of
container images. `scripts/cleanup_unwanted.sh` deletes them and keeps the finished app.
How to build is described in [mXterm-build-app.md](mXterm-build-app.md).

**In a hurry?** As your normal user, in the project folder:

```bash
scripts/cleanup_unwanted.sh --dry-run    # shows what would be deleted
scripts/cleanup_unwanted.sh              # deletes it
```

> **The second command does not ask before deleting.** Always look at the dry run first.

## Contents

1. [What is deleted, and what stays](#1-what-is-deleted-and-what-stays)
2. [When to use it](#2-when-to-use-it)
3. [Clean up step by step](#3-clean-up-step-by-step)
4. [Free even more space](#4-free-even-more-space)
5. [Which clean-up command does what](#5-which-clean-up-command-does-what)
6. [When something goes wrong](#6-when-something-goes-wrong)

## 1. What is deleted, and what stays

### Deleted

| What | Where | Size | How to get it back |
|---|---|---|---|
| Compiled files, and pictures of the app taken by the tests | `target/` | About 4 GB | The next full build makes them again |
| **Everything that is not from the current version**, such as archives of older versions, or files you put there yourself | `dist/` | 1 MB per archive | **Not possible** |
| Backup files of editors and patch tools: `*~`, `*.swp`, `*.orig`, `*.rej`, `*.rs.bk` | Anywhere in the project | Small | **Not possible** |
| Folders of interrupted tests, `mXterm-test.*` | `$XDG_RUNTIME_DIR`, usually `/run/user/1000` | Small | Not needed again |
| Container images made by the full build: `mxterm-builder` and `mxterm-distro-*` | podman | About 9 GB | The next full build makes them again |

The *current version* is `APP_VERSION` in `app.properties`.

> **Do you want to keep the archives of an older version?** Copy them from `dist/` to a
> folder outside the project first.

### Not deleted

- **The finished app:** the program, archives, checksums and `README.txt` of the current
  version in `dist/`
- **The source code**, scripts and guides
- **The logs of the builds** in `logs/`. Delete old ones yourself.
- **Your settings and saved passwords**
- **Container images that were downloaded**, because other programs may use them. See
  [section 4](#4-free-even-more-space).
- **What `scripts/setup-dev.sh` installed**, and the Rust libraries in `~/.cargo`

## 2. When to use it

**Use it** when you have finished building and testing, and want the disk space back.

**Do not use it** between builds while you are still working on the app. Without the
compiled files and images, the next full build takes much longer and has to download
packages again.

**Before you use it**, look at the pictures in `target/shots-distros/` if you are going to
publish the build. They show the app on each system, and are deleted too.

You need:

- A finished build of the current version in `dist/`, from `scripts/build_app.sh` or
  `scripts/build_app.sh quick`. Without one, the script deletes nothing.
- Your normal user. Do not use `sudo`.
- No build or test running in the project folder.

## 3. Clean up step by step

### Step 1: See what would be deleted

```bash
scripts/cleanup_unwanted.sh --dry-run
```

The output looks like this, with the real versions and date. Some lines are left out here, marked with
`...`:

```text
This would be deleted:
     4.0G  target  (compiled files, and pictures from the tests)
     1.0M  dist/mxterm-OLD_VERSION-arch-x86_64.tar.gz  (not from the current version, VERSION)
     4.0K  src/main.rs~  (backup file)
  Container images made by the full build; they share parts, so the sum is smaller:
  1.45 GB  localhost/mxterm-distro-debian13
  2.05 GB  localhost/mxterm-builder
  ...

Kept in dist/, mXterm VERSION (DATE):
     2.1M  dist/mxterm
     972K  dist/mxterm-VERSION-rocky10-x86_64.tar.gz
     4.0K  dist/mxterm-VERSION-rocky10-x86_64.tar.gz.sha256
  ...

Kept, as other programs may use them: downloaded container images. To delete them too:
  ...

Nothing was deleted. To delete it, run: scripts/cleanup_unwanted.sh
```

Each line under *This would be deleted* shows the size, the name and, for files and folders,
the reason.

### Step 2: Check the list

Is there anything that you still need? Look at the lines with `dist/` and *backup file*,
because those files cannot be made again. Copy what you want to keep to a folder outside the
project.

### Step 3: Delete

```bash
scripts/cleanup_unwanted.sh
```

It shows the same list, now under *Deleting*, and says at the end how much space it freed:

```text
Done. About 13GB of disk space were freed.
```

If there was nothing to do, it says `Done. There was nothing to delete.` You can run it as
often as you like.

### Step 4: Check that the app is still there

```bash
dist/mxterm --version
```

## 4. Free even more space

After a full build, about 3 GB of downloaded system images are left. The script lists them at
the end of its output, together with the command that deletes them.

Use that command only if you do not need these images for anything else. The next full build
downloads them again.

The libraries that Rust downloaded are in `~/.cargo`. All Rust projects of your user share
them, so it is best to leave them.

## 5. Which clean-up command does what

| | `scripts/cleanup_unwanted.sh` | `scripts/build_app.sh clean` |
|---|---|---|
| Compiled files in `target/` | Deleted | Deleted |
| **Finished app in `dist/`** | **Kept** | **Deleted** |
| Container images made by the build | Deleted | Kept |
| Backup files, folders of interrupted tests | Deleted | Kept |
| Can show first what it would delete | Yes, with `--dry-run` | No |
| **Use it** | After a build, to free disk space | To start again from nothing |

## 6. When something goes wrong

If the message ends with `Nothing was deleted.`, everything is still as it was.

| Message | Solution |
|---|---|
| `run this as your normal user, without sudo` | Run the script without `sudo` in front. |
| `a build is still running` or `a build or test is still running` | Wait until it has finished, or stop it. An editor that checks Rust code in the background can cause this too; then try again a moment later. |
| `dist/mxterm does not exist` | There is no finished app yet. Build it with `scripts/build_app.sh`, or only for this computer with `scripts/build_app.sh quick`. |
| `dist/mxterm is ... but app.properties says version ...` | The version was changed after the last build. If you want to keep the old archives, copy them elsewhere. Then build again. |
| `... does not match its checksum` | The archive is damaged, or its `.sha256` file is missing. Build again with `scripts/build_app.sh`. |
| `the image ... is in use by the container ...` | If no build is running, an interrupted one left the container behind. The message says how to remove it. |
| `podman does not work` | The reason is above this message. |
| `could not delete ...` | The file or folder probably belongs to another user. `ls -ld` with its path shows the owner. If it is `root`, make it yours with `sudo chown -R "$USER"` and the path, then run the script again. |
| `Permission denied` when starting the script | It lost its permission when it was copied. Run `chmod +x scripts/*.sh`. |

`scripts/cleanup_unwanted.sh --help` shows a short summary in the terminal.
