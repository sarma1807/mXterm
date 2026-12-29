# Building mXterm

This guide shows how to turn the source code into the finished app, where the files are
afterwards, and what is in them. How to change the app is described in
[mXterm-development.md](mXterm-development.md).

**In a hurry?** On Rocky Linux 10, as your normal user, in the project folder:

```bash
scripts/setup-dev.sh         # once per computer: installs what the build needs
scripts/build_app.sh         # builds and tests everything
ls dist/                     # the finished files
```

## Contents

1. [Before the first build](#1-before-the-first-build)
2. [Choose the right build](#2-choose-the-right-build)
3. [The full build](#3-the-full-build)
4. [The quick build](#4-the-quick-build)
5. [Where the finished files are](#5-where-the-finished-files-are)
6. [Check, start and publish them](#6-check-start-and-publish-them)
7. [Build a new version](#7-build-a-new-version)
8. [Free the disk space](#8-free-the-disk-space)
9. [When something goes wrong](#9-when-something-goes-wrong)

## 1. Before the first build

| | |
|---|---|
| **System** | Rocky Linux 10. A virtual machine is fine. |
| **Processor** | 64-bit Intel or AMD with x86-64-v3: Intel since about 2013, AMD since about 2015. In a virtual machine, set the processor type to `host`. |
| **Memory** | 8 GB or more is recommended; the full build used up to 4.6 GB on a computer with 12 processor cores |
| **Free disk space** | 20 GB for the full build, 5 GB for the quick one |
| **Internet** | Needed for every full build. The first one downloads about 4 GB. |
| **User** | Your normal user. Do not use `sudo` or root for building. |

Prepare the computer once. This installs everything that the build needs, and asks for your
password for `sudo`:

```bash
scripts/setup-dev.sh
```

It is ready when the output says `This computer is ready.`
[mXterm-development.md](mXterm-development.md#2-set-up-your-computer) lists what is
installed, and why.

## 2. Choose the right build

| | Full build | Quick build |
|---|---|---|
| **Command** | `scripts/build_app.sh` | `scripts/build_app.sh quick` |
| **Use it for** | Files to publish | Trying the finished app on your own computer |
| **Runs on** | All supported systems | Rocky Linux 10 and its relatives, such as AlmaLinux 10 |
| **Tests** | All | None |
| **Time** | About 15 minutes the first time, then 2 to 3 if nothing changed | 1 to 2 minutes |
| **If it fails** | `dist/` stays as it was | `dist/` stays as it was if compiling fails |

> **The quick build empties `dist/`**, including the archives of an earlier full build. Copy
> them to another folder first if you still need them.

The times were measured on a computer with 12 processor cores and a fast connection. Others can take
much longer.

Both leave your own mXterm settings and saved passwords alone. Only one build can run at a time.

While you change the code, use `scripts/build_app.sh run` instead. It leaves `dist/` alone.
`scripts/build_app.sh help` lists all commands.

### The log of each build

Each build saves its full output in a new file in the folder `logs/`, also when it fails. The name
has the date and time when the build started, such as `logs/buildLog_20261227-143005.log` for 27
December 2026, 14:30:05. The last line on the screen says which file it is.

The log ends with the times of the build, which are also shown on the screen:

```text
Build started:  27 Dec 2026, 14:30:05
Build ended:    27 Dec 2026, 14:32:31
Time taken:     2 min 26 s
Result:         successful
```

The result can also be `failed`, or `cancelled` if you pressed Ctrl+C.

The log of a full build also has details that the screen does not show, such as the output of
the container builds and of each interface test. `scripts/build_app.sh dev` saves a log too; the
other commands do not. No script deletes the logs, so delete old ones yourself.

## 3. The full build

```bash
scripts/build_app.sh
```

You can leave it alone; it asks nothing. No windows open, because the tests use a hidden desktop.
Avoid heavy work on the computer meanwhile, as some tests depend on timing.

It prints a heading for each step:

| Step | What happens |
|---|---|
| *Checking this machine* | Is everything from `setup-dev.sh` installed? |
| *Compiling both versions and checking* | Compiles the app twice, as explained below. Also checks formatting, code quality, known vulnerabilities and licence texts. |
| *Waiting for the version for other systems* | The second version is compiled in a container, which can take longer. |
| *Testing* | Unit, integration and interface tests |
| *Packing* | Makes an archive for each system |
| *Testing the start script* | Does it explain clearly what is wrong on systems that cannot run the app? |
| *Testing on every system* | Unpacks each archive in a container of its system, installs only what the app says it needs, and uses the app |
| *Replacing the files in dist/* | Only now are the old files replaced |

If a step fails, the build stops and says at which step, and whether `dist/` was changed.

### Why it compiles two versions

| Version | Compiled on | Runs on | Used for |
|---|---|---|---|
| *native* | Your computer | x86-64-v3 processors, which Rocky Linux 10 requires anyway | The archive for Rocky Linux 10 |
| *portable* | Debian 13, in a container | Every 64-bit Intel and AMD processor | All other archives |

Debian 13 has the oldest libraries of the systems that get the portable version. That
is why the result also runs on the newer ones.

## 4. The quick build

```bash
scripts/build_app.sh quick
```

It ends with the files it made:

```text
Final program: /home/you/mXterm/dist/mxterm
Archive:       /home/you/mXterm/dist/mxterm-VERSION-x86_64.tar.gz
Checksum:      /home/you/mXterm/dist/mxterm-VERSION-x86_64.tar.gz.sha256
To start it:   dist/mxterm
Nothing was tested. For files to publish, run scripts/build_app.sh
```

## 5. Where the finished files are

Everything is in the folder **`dist/`** of the project. The names begin with the name and version from
`app.properties`. Below, `VERSION` stands for the version.

### After a full build

```text
dist/
├── mxterm                                      the app for this computer
├── mxterm-VERSION-rocky10-x86_64.tar.gz        an archive for each system ...
├── mxterm-VERSION-rocky10-x86_64.tar.gz.sha256 ... and its checksum
├── mxterm-VERSION-fedora-x86_64.tar.gz
├── mxterm-VERSION-fedora-x86_64.tar.gz.sha256
├── mxterm-VERSION-debian13-x86_64.tar.gz
├── mxterm-VERSION-debian13-x86_64.tar.gz.sha256
├── mxterm-VERSION-ubuntu-x86_64.tar.gz
├── mxterm-VERSION-ubuntu-x86_64.tar.gz.sha256
├── mxterm-VERSION-arch-x86_64.tar.gz
├── mxterm-VERSION-arch-x86_64.tar.gz.sha256
├── mxterm-VERSION-opensuse-x86_64.tar.gz
├── mxterm-VERSION-opensuse-x86_64.tar.gz.sha256
└── README.txt                                  instructions for users
```

| File | Size | What it is |
|---|---|---|
| `mxterm` | 2.1 MB | The app as a single file that can be started directly. It is the native version, so use it on Rocky Linux 10. |
| `mxterm-….tar.gz` | 1 MB each | What users download |
| `mxterm-….tar.gz.sha256` | 100 bytes each | Lets users check that their download is complete |
| `README.txt` | 4 KB | How to start and use the app: a copy of `docs/mXterm-README.txt` |

Which archive is for which system:

| Archive | For | Tested on |
|---|---|---|
| `rocky10` | Rocky Linux, AlmaLinux and RHEL 10 | Rocky Linux 10, AlmaLinux 10 |
| `fedora` | Fedora 42 or newer | Fedora 42 and 45 |
| `debian13` | Debian 13 or newer | Debian 13 |
| `ubuntu` | Ubuntu 25.10 or newer | Ubuntu 25.10 and 26.04 |
| `arch` | Arch Linux | Arch Linux |
| `opensuse` | openSUSE Tumbleweed | openSUSE Tumbleweed |

### Inside each archive

The files are at the top level, without a folder around them:

| File | Size | What it is |
|---|---|---|
| `mxterm` | 5 KB | **The file that users start.** A small script that checks whether the computer can run the app. If something is missing, it says how to install it. |
| `mxterm.bin` | 2.1 MB | The app itself. The script starts it, so both have to stay in the same folder. |
| `README.txt` | 4 KB | The same `README.txt` as above |
| `THIRD-PARTY-LICENSES.txt` | 175 KB | Licences of the libraries in the app |

So `mxterm` in an archive is the start script, while `dist/mxterm` is the app itself.

### After a quick build

```text
dist/
├── mxterm                               the app
├── mxterm-VERSION-x86_64.tar.gz         the app, README.txt and licences, without the start script
└── mxterm-VERSION-x86_64.tar.gz.sha256  its checksum
```

`README.txt` is a copy of `docs/mXterm-README.txt`. This archive has no system in its name. That is how you recognise one that is not meant for
publishing.

### What the app needs to run

The app is a normal Linux program (ELF, 64-bit). It does not contain GTK, libadwaita, VTE and
libsecret, but uses those of the system. That keeps it small, and is why each
system has to have them installed. There is no installer: the app runs from any folder.

## 6. Check, start and publish them

Start the app on this computer:

```bash
dist/mxterm
```

If mXterm is already open, this only brings its window to the front. Close it first to
see the new build.

Show name, version and release date:

```console
$ dist/mxterm --version
mXterm VERSION (DATE)
```

Check that the archives match their checksums:

```bash
(cd dist && sha256sum -c *.sha256)
```

Try an archive the way a user does:

```bash
mkdir /tmp/try-mxterm
tar xzf dist/mxterm-*-rocky10-x86_64.tar.gz -C /tmp/try-mxterm
/tmp/try-mxterm/mxterm
```

Before you publish, look at the pictures in `target/shots-distros/`. They show the app on
each system, as photographed by the tests.

Then publish all `.tar.gz` and `.sha256` files and `README.txt`. `dist/mxterm` does not
need to be published; the archives contain the app.

## 7. Build a new version

1. In `app.properties`, set `APP_VERSION`, such as `1.1.0`, and `APP_VERSION_DATE`, such as
   `31-JAN-2027`. The file names, `--version` and the About dialog follow them.
2. Run the full build: `scripts/build_app.sh`

Never change `APP_ID`. The users' settings and saved passwords are stored under it.

## 8. Free the disk space

```bash
scripts/cleanup_unwanted.sh --dry-run    # only lists what would be deleted
scripts/cleanup_unwanted.sh              # deletes it, without asking
```

This deletes the compiled files in `target/` and the container images made by the build. The
finished files in `dist/` stay. The next build takes longer again.

The system images that were downloaded stay, because other programs may use them.
The script lists them. [mXterm-cleanup.md](mXterm-cleanup.md) explains everything in detail.

`scripts/build_app.sh clean` is different: it deletes `target/` **and `dist/`**.

## 9. When something goes wrong

The build says at which step it stopped; the reason is above that line, and in the
[log of the build](#the-log-of-each-build). After solving the
problem, run the same command again. What is already compiled or downloaded is used again.

| Problem | Solution |
|---|---|
| `Permission denied` when starting a script | The files lost their permissions when they were copied. Run `chmod +x scripts/*.sh scripts/*.py scripts/fake-incus/incus`. |
| `run this as your normal user, without sudo` | Run the script without `sudo` in front. |
| `Rust is not installed` or `headers for ... are missing` | Run `scripts/setup-dev.sh`. |
| `this computer is not ready` | The lines above say what to do. |
| `the first full build needs 20 GB of free space` | Free some space in the folder it names. The one under `~/.local/share/containers` holds the container images, which need 12 GB in the end. |
| `another build_app.sh is still running` | Wait until it has finished, or stop it. |
| `the version for other systems was not built`, or a system fails with a message about downloading | Usually the internet connection or the server of that system. Try again later. |
| `cargo audit` reports a vulnerability | A problem in a library has become known since the last build. Update that library, for example with `cargo update -p NAME`, and test again. |
| `cannot update the lock file ... because --locked was passed` | `Cargo.toml` was changed. Run `cargo build` once. |
| A single interface test fails | The computer was probably too busy. Run `scripts/build_app.sh test`. |
| One system fails in *Testing on every system* | After an earlier full build that passed, `scripts/build_app.sh test-distros fedora42` repeats the test for one system with the archive in `dist/`. |
| `... does not exist; it is made by the full build` | `test-launcher` and `test-distros` need the files of a full build that passed. Run `scripts/build_app.sh`. |
