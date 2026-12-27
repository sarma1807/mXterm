# Developing mXterm

This guide takes you from a fresh computer to a running development build, and then
through testing and releasing a change. What the app does is described in the
[README](mXterm-README.md).

**In a hurry?** On Rocky Linux 10, as your normal user, in the project folder:

```bash
scripts/setup-dev.sh         # once per computer: installs everything
scripts/build_app.sh run     # builds the app and starts it
scripts/build_app.sh test    # runs all tests
```

## Contents

1. [What you need](#1-what-you-need)
2. [Set up your computer](#2-set-up-your-computer)
3. [Build and run the app](#3-build-and-run-the-app)
4. [Make a change](#4-make-a-change)
5. [Test](#5-test)
6. [Find your way around the code](#6-find-your-way-around-the-code)
7. [Build a release](#7-build-a-release)
8. [Clean up](#8-clean-up)
9. [When something goes wrong](#9-when-something-goes-wrong)

## 1. What you need

| | |
|---|---|
| **System** | Rocky Linux 10 with a graphical desktop. A virtual machine is fine. |
| **Processor** | 64-bit Intel or AMD with x86-64-v3: Intel since about 2013, AMD since about 2015. In a virtual machine, set the processor type to `host`. |
| **Free disk space** | About 5 GB. For the full release build, about 20 GB. |
| **Internet** | For system packages and Rust libraries, and system images for the full release build. |
| **User** | Your normal user, who may use `sudo`. Do not work as root. |

The app also *runs* on other Linux systems, but it is *developed* on Rocky Linux 10. The
release build makes the versions for the other systems in containers, so you do not need
those systems yourself.

## 2. Set up your computer

Get a copy of the project folder, open a terminal in it, and run:

```bash
scripts/setup-dev.sh
```

Run it as your normal user, **without** `sudo` in front. It asks for your password when it
needs it. It takes about five minutes, most of it for compiling `cargo-audit`.

It is ready when the output ends like this:

```text
Everything is installed: Rust 1.97.1, GTK 4.16.7.

This computer is ready. Next:
```

If something is not right, it says what and how to fix it. Then run it again; that is
always safe, because it only adds what is missing.

To only check, without changing anything:

```bash
scripts/setup-dev.sh --check
```

### What the script changes

- It **installs system packages** with `dnf`, as listed below.
- It **enables CRB**, an official package source of Rocky Linux that is off by default.
  `libadwaita-devel` and `vte291-gtk4-devel` are only available there.
- It **installs `cargo-audit`** into `~/.cargo`, for your user only.

### What it installs, and why

| Packages | Used for |
|---|---|
| `rust` `cargo` `clippy` `rustfmt` `gcc` `pkgconf-pkg-config` | Compiling, checking and formatting the code |
| `gtk4-devel` `libadwaita-devel` `vte291-gtk4-devel` `libsecret-devel` | The libraries for the interface, the terminal and the keyring |
| `openssh-clients` `gnome-keyring` `redhat-mono-vf-fonts` | Running the app: connections, saved passwords, the default font |
| `openssh-server` `openssl` | The tests' own SSH server |
| `mutter` `xorg-x11-server-Xwayland` `dbus-daemon` | The hidden desktop that the tests use |
| `python3` `python3-gobject-base` `curl` `libsecret` `xorg-x11-xauth` `xprop` `procps-ng` `diffutils` `flatpak` `gvfs-client` | Tools and files that single tests rely on |
| `podman` | Building and testing the versions for other systems |
| `tar` `gzip` `desktop-file-utils` | Packing the release |

The list itself is in `scripts/setup-dev.sh` and nowhere else. **If your change needs
another package, add it there**, with a comment that says what for.

You do not need `rustup`. The Rust compiler of Rocky Linux is used on purpose. It has to
be version 1.92 or newer.

## 3. Build and run the app

```bash
scripts/build_app.sh run
```

This compiles a development build and starts it. The first time takes a minute or more, because
all libraries are compiled too. After that, only what you changed is compiled again.

> **Close mXterm first if you already use it.** Only one mXterm runs at a time. If one is
> open, your new build only brings its window to the front and ends, and you are looking
> at the old version.

> **The development build uses your real settings and passwords**, in
> `~/.config/com.oramad.mXterm`. To try things with separate settings, use another folder:
>
> ```bash
> XDG_CONFIG_HOME=/tmp/mxterm-dev scripts/build_app.sh run
> ```
>
> The key for saved passwords is still shared, because it is in your keyring. So do not
> choose *Delete Saved Passwords* there: it would delete the key for your real ones too.

### All commands

| Command | What it does |
|---|---|
| `scripts/build_app.sh run` | Development build, then starts the app |
| `scripts/build_app.sh dev` | Development build only |
| `scripts/build_app.sh check` | Formatting, lints, known vulnerabilities, licence texts |
| `scripts/build_app.sh test` | Unit, integration and interface tests |
| `scripts/build_app.sh bench` | Measures start time, memory and output speed |
| `scripts/build_app.sh quick` | Release build for Rocky Linux 10 only, **without tests** |
| `scripts/build_app.sh` | Full release for all systems, with all tests |
| `scripts/build_app.sh test-launcher` | Tests the start script of the archives in `dist/` |
| `scripts/build_app.sh test-distros` | Tests the archives in `dist/` on their systems |
| `scripts/build_app.sh clean` | Deletes `target/` and `dist/` |
| `scripts/build_app.sh help` | Shows this list |

Only one of these can run at a time.

## 4. Make a change

1. **Change the code.** [Section 6](#6-find-your-way-around-the-code) shows where things are.
2. **Try it:** `scripts/build_app.sh run`
3. **Format it:** `cargo fmt`
4. **Check it:** `scripts/build_app.sh check`. Warnings count as errors.
5. **Test it:** `scripts/build_app.sh test`

Good to know:

- **Add a test** for what you changed. Section 5 shows how.
- **Update the user guides** when users will notice the change: `docs/mXterm-app-details.md`, its short
  version `docs/mXterm-README.md`, and the plain text `docs/mXterm-README.txt`. The build copies that
  last one into every archive as `README.txt`; nothing generates it.
- **Keep comments short**, and let them say why something is done, not what.
- **Libraries** are fixed to exact versions in `Cargo.lock`, and the scripts only build with
  those. After changing `Cargo.toml`, run `cargo build` once to update that file.
- **`gtk4`, `libadwaita`, `vte4` and `libsecret`** in `Cargo.toml` have to be upgraded together, to
  versions that work with Rocky Linux 10.

## 5. Test

```bash
scripts/build_app.sh test
```

This runs three kinds of tests:

| Kind | Where | What they test |
|---|---|---|
| Unit | At the end of many files in `src/`, and `src/sftp/tests.rs` | Single functions |
| Integration | `tests/` | Reading `app.properties` |
| Interface | `scripts/ui-test.sh` | The real app, with a real SSH server |

The interface tests run on a **hidden desktop**. No windows appear, and your own settings,
passwords, SSH keys and Incus containers are not used. You can keep working meanwhile.

### Run only some tests

Unit tests whose name contains a text:

```bash
cargo test --locked folders
```

Single interface tests. The app has to be built for testing first, and again after each
change to the code:

```bash
cargo build --locked --profile bench-ui --features dev-hooks
scripts/ui-test.sh target/bench-ui/mXterm key_login tabs_and_splits
```

To list the names of all interface tests:

```bash
sed -n 's/^scenario_\([a-z0-9_]*\)().*/\1/p' scripts/ui-test.sh
```

Put `VERBOSE=1` in front of `scripts/ui-test.sh` to see the output of tests that pass, too.

### Write an interface test

An interface test is a function in `scripts/ui-test.sh` whose name starts with `scenario_`.
It is found by that name. `drive` starts the app and passes it one command after another:

```bash
scenario_a_second_tab_opens() {
    drive "wait 800" "expect tabs 1" "action win.new-tab" "wait 500" "expect tabs 2" quit
}
```

- `action` runs a menu command, `type` types into the terminal (`\\n` is Enter), and
  `until` waits for a text to appear in it.
- `expect` fails the test if something is not as it should be.
- End with `quit`.

All commands are listed at the top of `src/dev_hooks.rs`. That file is only compiled with
the feature `dev-hooks`, which is never in a release.

## 6. Find your way around the code

mXterm is written in Rust, with GTK 4 and libadwaita for the interface and VTE for the
terminal. It does not implement SSH itself: it runs the `ssh` program of the system.

[mXterm-app-structure.md](mXterm-app-structure.md) describes every file and how the parts work
together.

| Place | Content |
|---|---|
| `src/main.rs` | Where the program starts |
| `src/ui/` | Everything you see: windows, tabs, side panel, dialogs |
| `src/ui/window/` | Split view, typing in several terminals, width of the side panel |
| `src/ui/sidebar/` | Groups of Incus containers; starting and stopping them |
| `src/ui/style.css` | Colours and spacing |
| `src/terminal/` | Terminal colours, and starting programs in a terminal |
| `src/session/` | Saved sessions and folders, and importing from `~/.ssh/config` |
| `src/ssh/` | The command lines for `ssh`, and sharing connections |
| `src/askpass/` | Passing a saved password to `ssh` |
| `src/vault/` | The encrypted password file and its key |
| `src/sftp/` | Listing and copying files on a server |
| `src/incus.rs` | The commands for Incus containers |
| `src/command.rs` | Running `ssh -G` and `incus`, and reading what they print |
| `src/config/` | Reading and saving `config.toml` |
| `src/dev_hooks.rs` | Remote control for the tests |
| `scripts/` | Setup, building, testing and packing |
| `resources/icon.svg` | The icon |
| `app.properties` | Name, version, date and web address of the app |

Rules that keep the app fast and safe:

- **Never block the interface.** File transfers run on a thread of their own; other
  programs are waited for with `async`.
- **Never let a password appear** in a command line, an environment variable or a log. A
  test checks this.
- **Use `#[weak]` references in signal handlers.** A strong reference to a window or widget
  from itself keeps it in memory for ever. The test `dialogs_and_windows_are_freed`
  catches this for dialogs and windows.
- **Raise `FORMAT_VERSION`** in `src/config/mod.rs` when older versions of the app could not
  read the new `config.toml`.

## 7. Build a release

This is the short version. [mXterm-build-app.md](mXterm-build-app.md) explains the build and
its files in detail.

1. Set `APP_VERSION` and `APP_VERSION_DATE` in `app.properties`. Never change `APP_ID`: the
   users' settings and passwords are stored under it. Write the same version into
   `docs/mXterm-README.txt`, or the build stops at once.
2. Run the full build:

   ```bash
   scripts/build_app.sh
   ```

3. Publish the files that it lists at the end: an archive with a checksum for each
   system, and `README.txt`. They are in `dist/`.

The full build runs every check and test, and tries each archive in a container of its
system. `dist/` is only replaced if everything passes. The first time, it downloads
about 4 GB.

Pictures of the app on each system are in `target/shots-distros/`. Look at them before
you publish.

For a program to try on your own computer, `scripts/build_app.sh quick` is enough. It
**empties `dist/`** and skips all tests, so do not publish its result.

## 8. Clean up

```bash
scripts/cleanup_unwanted.sh --dry-run    # only lists what would be deleted
scripts/cleanup_unwanted.sh              # deletes it, without asking
```

It deletes the compiled files in `target/`, old files in `dist/`, and the container images
made by the full build. The current program in `dist/`, the source code and your settings
stay. It needs a finished build in `dist/`. [mXterm-cleanup.md](mXterm-cleanup.md) explains
everything in detail.

## 9. When something goes wrong

Start with `scripts/setup-dev.sh --check`. It finds most problems and says how to fix them.

| Problem | Solution |
|---|---|
| `run this as your normal user, without sudo` | Run the script without `sudo` in front. |
| `development needs Rocky Linux 10` | Use a computer or virtual machine with Rocky Linux 10. |
| `the processor is too old, or the virtual machine hides its features` | In a virtual machine, set the processor type to `host`. |
| `Your user cannot create user namespaces` | Follow the steps shown below the message, then log in again. |
| `XDG_RUNTIME_DIR is not set` | Log in directly as your user, not with `su` or `sudo`. |
| Rust is too old, and its path is in `~/.cargo` | It comes from `rustup`. Run `rustup update`. |
| `another build_app.sh is still running` | Wait until it has finished, or stop it. |
| `needs a graphical desktop` | Start the app on a desktop. The tests also work without one. |
| Your change is not visible in the app | Another mXterm is still open. Close it and start again. |
| `cannot update the lock file ... because --locked was passed` | You changed `Cargo.toml`. Run `cargo build` once. |
| A single interface test fails | Run it alone, as shown in [section 5](#run-only-some-tests). If it passes alone, the computer was probably too busy. |
