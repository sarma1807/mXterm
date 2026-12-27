# How mXterm is built up

This guide shows how the source code is organised, what each file does, and how the parts
work together. To set up a computer for changing the app, see
[mXterm-development.md](mXterm-development.md).

**In short:** mXterm is a terminal and SSH app for Linux, written in Rust. GTK 4 and
libadwaita draw the windows, and VTE is the terminal inside them. The app does not implement SSH
logins itself: it runs the `ssh` program of the system.

## Contents

1. [Folders](#1-folders)
2. [What you see, and which file makes it](#2-what-you-see-and-which-file-makes-it)
3. [How the parts fit together](#3-how-the-parts-fit-together)
4. [Every file](#4-every-file)
   - [Project folder](#project-folder)
   - [`src/`: the app itself](#src-the-app-itself)
   - [`src/ui/`: windows and dialogs](#srcui-windows-and-dialogs)
   - [`src/terminal/`, `src/session/`, `src/ssh/`](#srcterminal-terminal-colours-and-programs)
   - [`src/askpass/`, `src/vault/`](#srcaskpass-handing-passwords-to-ssh)
   - [`src/sftp/`, `src/config/`](#srcsftp-files-on-a-server)
   - [`scripts/`: building and testing](#scripts-building-and-testing)
5. [Where to start for common changes](#5-where-to-start-for-common-changes)

## 1. Folders

```text
mXterm/
├── .cargo/              settings for the Rust compiler
├── logs/                a log of each build
├── scripts/             setting up, building, testing, packing, cleaning up
│   └── fake-incus/      stands in for Incus in the tests
└── src/                 the source code of the app
    ├── askpass/         hands saved passwords to ssh
    ├── config/          reads and writes the settings
    ├── session/         saved connections and their folders
    ├── sftp/            files on a server
    ├── ssh/             command lines and connections for ssh
    ├── terminal/        terminal colours, and programs in a terminal
    ├── ui/              everything you see
    │   ├── sidebar/     parts of the side panel
    │   └── window/      parts of the main window
    └── vault/           the encrypted password file
```

This guide does not cover `build_support`, `dist`, `docs`, `plans`, `resources`, `target`
and `tests`.

## 2. What you see, and which file makes it

```text
┌─ Window ──────────────────────────────────────────────── window.rs ─┐
│ ┌─ Side panel ─┐ ┌─ Tab bar ──────────────────────────────────────┐ │
│ │ sidebar.rs   │ │ window.rs                                      │ │
│ │              │ ├─ Tab ─────────────────── tab.rs ─┬─ Files ─────┤ │
│ │ ▾ Folder     │ │ ┌─ Pane ───────── pane.rs ─────┐ │ file_       │ │
│ │    Session   │ │ │ find bar       (find_bar.rs) │ │ panel.rs    │ │
│ │ ▾ Incus      │ │ │ $ terminal                   │ │             │ │
│ │    Container │ │ └──────────────────────────────┘ │ only for    │ │
│ │              │ │ ┌─ Pane ───────────────────────┐ │ SSH tabs    │ │
│ │              │ │ │ $ another terminal           │ │             │ │
│ │              │ │ └──────────────────────────────┘ │             │ │
│ └──────────────┘ └──────────────────────────────────┴─────────────┘ │
└─────────────────────────────────────────────────────────────────────┘
```

- A **window** has a side panel and any number of tabs.
- A **tab** has one or more panes, and for SSH connections also a file panel.
- A **pane** is one terminal with its find bar.
- The **split view** (`window/split_view.rs`) shows up to four tabs next to each other.
- **Multi-execution** (`window/multi_exec.rs`) sends what you type to all unlocked terminals in the
  split view.

All these files are in `src/ui/`.

## 3. How the parts fit together

### The layers

| Layer | Folders and files | Task |
|---|---|---|
| Interface | `ui/` | Shows everything and reacts to the user |
| Shared state | `ui/context.rs` | Gives all windows access to settings, passwords and `askpass` |
| Functions | `session/` `ssh/` `sftp/` `askpass/` `vault/` `terminal/` `incus.rs` | Do the work |
| Basics | `config/` `command.rs` `random.rs` `app_info.rs` | Used by the layers above |

### What happens at the start

1. `main.rs` looks at how the program was started. `ssh` can start it to ask for a password;
   then only `askpass/helper.rs` runs, without a window.
2. Otherwise `ui/mod.rs` starts GTK, closes SSH connections left by a crash, and loads the
   settings, colours and shortcuts.
3. It opens a window with one local terminal.

Only one mXterm runs at a time. Starting it again brings the window of the first one to the front.

### What happens when you open an SSH session

1. `ui/sidebar.rs` notices the click, and `ui/window.rs` opens a new tab.
2. `ui/pane.rs` asks `ssh/resolve.rs` which user and host the session really leads to.
   That tells which password prompt a saved password may answer.
3. `ssh/arguments.rs` builds the command line, and `terminal/process.rs` starts `ssh` in
   the terminal.
4. If a password is saved, `ssh` starts mXterm as its helper. `askpass/helper.rs` asks the
   running app, and `askpass/server.rs` answers with the password from `vault/`.
5. All terminals of the tab and its file panel share this one connection, so you log in
   only once. Closing the tab ends it; see `ssh/connection.rs`.

### Where data is kept

| Data | Place | Code |
|---|---|---|
| Settings and saved sessions | `~/.config/com.oramad.mXterm/config.toml` | `src/config/` |
| Saved passwords, encrypted | `~/.config/com.oramad.mXterm/vault.bin` | `src/vault/format.rs` |
| The key for the passwords | The keyring of the desktop | `src/vault/keyring.rs` |
| Sockets of open connections | `$XDG_RUNTIME_DIR/mXterm/` | `src/ssh/connection.rs` |

### Good to know when reading the code

- **`mod.rs`** is the entrance to its folder: it says which files belong to it and what other parts
  may use. `sidebar.rs` and `window.rs` do the same for the folders `sidebar/` and `window/`.
- **`mod imp`** in the interface files holds the data of a widget. The functions follow
  below it. This is the usual pattern for GTK in Rust.
- **Tests** are at the end of many files, under `mod tests`.

## 4. Every file

### Project folder

| File | Description |
|---|---|
| `app.properties` | Name, version, release date, web address and permanent ID of the app. |
| `build.rs` | Checks `app.properties` before compiling and puts its values into the program. |
| `Cargo.toml` | Lists the Rust libraries, and how to compile for development, tests and release. |
| `Cargo.lock` | The exact version of every library; written by Cargo, not by hand. |
| `rustfmt.toml` | Rules for formatting the code with `cargo fmt`. |
| `.cargo/config.toml` | Tells the compiler to build for x86-64-v3 processors. |

### `src/`: the app itself

| File | Description |
|---|---|
| `src/main.rs` | Where the program starts; handles `--version` and `--help`, or starts the interface. |
| `src/app_info.rs` | Name, version and ID of the app for the rest of the code, from `app.properties`. |
| `src/command.rs` | Runs a program without a terminal and returns what it printed. |
| `src/incus.rs` | Builds the commands for Incus containers and reads the list of containers. |
| `src/random.rs` | Random bytes from the Linux kernel, for keys, tokens and IDs. |
| `src/dev_hooks.rs` | Lets the tests control the app from a script; never part of a release. |

### `src/ui/`: windows and dialogs

| File | Description |
|---|---|
| `src/ui/mod.rs` | Starts the GTK application, opens windows and defines the actions of the whole app. |
| `src/ui/context.rs` | What all windows share: settings, saved passwords and the password service for `ssh`. |
| `src/ui/window.rs` | The main window: tab bar, opening and closing tabs, confirmations. |
| `src/ui/tab.rs` | The content of a tab: its terminals with movable dividers, and the file panel. |
| `src/ui/pane.rs` | One terminal: starts its shell, `ssh` or container, reconnects, pastes and zooms. |
| `src/ui/find_bar.rs` | The bar for searching in the text of a terminal. |
| `src/ui/file_panel.rs` | The panel with the files of a server: browse, upload, download, rename and delete. |
| `src/ui/sidebar.rs` | The side panel: a tree of folders, SSH sessions and Incus containers. |
| `src/ui/session_editor.rs` | The dialog for creating and changing an SSH session, with its port forwards. |
| `src/ui/incus_editor.rs` | The dialog for creating and changing an Incus connection. |
| `src/ui/folders.rs` | Choosing, creating and renaming folders of the side panel. |
| `src/ui/preferences.rs` | The preferences dialog. |
| `src/ui/shortcuts.rs` | All keyboard shortcuts, and the window that lists them. |
| `src/ui/about.rs` | The About dialog, also shown for a moment at the start. |
| `src/ui/popups.rs` | Shows dialogs as windows of their own, so that they can be moved. |
| `src/ui/launcher.rs` | Adds the app to the menu of the desktop, or removes it, when the user asks. |
| `src/ui/theme.rs` | Applies the light or dark theme to the windows and all terminals. |
| `src/ui/style.css` | Colours and spacing that differ from the standard look. |

#### `src/ui/window/`: parts of the main window

| File | Description |
|---|---|
| `src/ui/window/menu.rs` | The main menu and its sub-menus. |
| `src/ui/window/split_view.rs` | Shows up to four tabs next to each other, with movable dividers. |
| `src/ui/window/multi_exec.rs` | Multi-execution: sends what is typed to all unlocked terminals in the split view. |
| `src/ui/window/sidebar_width.rs` | Lets the user drag the edge of the side panel. |
| `src/ui/window/tab_numbers.rs` | Numbers tabs with the same connection, such as "Name (1)" and "Name (2)". |

#### `src/ui/sidebar/`: parts of the side panel

| File | Description |
|---|---|
| `src/ui/sidebar/changes.rs` | Starts, stops and deletes the selected containers, one after the other. |
| `src/ui/sidebar/groups.rs` | Selects containers and arranges them in groups, which exist only in this app. |

### `src/terminal/`: terminal colours and programs

| File | Description |
|---|---|
| `src/terminal/mod.rs` | Entrance to this folder. |
| `src/terminal/palette.rs` | The terminal colours for the light and the dark theme. |
| `src/terminal/process.rs` | Starts programs in a terminal and tells whether one is still running. |

### `src/session/`: saved connections

| File | Description |
|---|---|
| `src/session/mod.rs` | What is saved for an SSH session, port forward or Incus connection, and whether it is valid. |
| `src/session/folders.rs` | Folders of saved connections: names, moving, renaming, and the tree for the side panel. |
| `src/session/groups.rs` | Groups of containers, and which container is in which group. |
| `src/session/import.rs` | Creates sessions from the hosts in `~/.ssh/config`. |

### `src/ssh/`: running `ssh`

| File | Description |
|---|---|
| `src/ssh/mod.rs` | Entrance to this folder. |
| `src/ssh/arguments.rs` | Builds the `ssh` command lines for terminals, single commands and file access. |
| `src/ssh/connection.rs` | The connection that a tab shares; ends it when the tab closes, or after a crash. |
| `src/ssh/resolve.rs` | Asks `ssh -G` which user, host and jump hosts a session really uses. |

### `src/askpass/`: handing passwords to `ssh`

| File | Description |
|---|---|
| `src/askpass/mod.rs` | What both sides below have in common, such as recognising a password prompt. |
| `src/askpass/helper.rs` | The side started by `ssh`: passes the question to the running app, or asks in the terminal. |
| `src/askpass/server.rs` | The side in the running app: answers with the saved password if `ssh` is allowed to have it. |

### `src/vault/`: saved passwords

| File | Description |
|---|---|
| `src/vault/mod.rs` | Saves, reads and deletes passwords. |
| `src/vault/format.rs` | Encrypts and decrypts the password file `vault.bin`. |
| `src/vault/keyring.rs` | Keeps the key for that file in the keyring of the desktop. |

### `src/sftp/`: files on a server

| File | Description |
|---|---|
| `src/sftp/mod.rs` | Connects over SFTP on a background thread; lists, renames and deletes files. |
| `src/sftp/transfer.rs` | Uploads and downloads files and folders, with progress and cancelling. |
| `src/sftp/tests.rs` | Tests the two files above with a real SFTP server on this computer. |

### `src/config/`: settings

| File | Description |
|---|---|
| `src/config/mod.rs` | All settings with their default values, and the version of the file format. |
| `src/config/store.rs` | Reads and saves `config.toml`, and never overwrites a file that it cannot understand. |

### `scripts/`: building and testing

Scripts that you run yourself:

| File | Description |
|---|---|
| `scripts/setup-dev.sh` | Installs everything needed for development; see [mXterm-development.md](mXterm-development.md). |
| `scripts/build_app.sh` | Builds, tests and packs the app; see [mXterm-build-app.md](mXterm-build-app.md). |
| `scripts/cleanup_unwanted.sh` | Deletes what a build leaves behind; see [mXterm-cleanup.md](mXterm-cleanup.md). |

Scripts for packing, used by `build_app.sh`:

| File | Description |
|---|---|
| `scripts/systems.sh` | The list of Linux systems that get an archive, and the packages the app needs there. |
| `scripts/pack_release.sh` | Packs an archive with a checksum for each system. |
| `scripts/launcher.sh` | The start script in each archive; says what is missing if the app cannot run. |
| `scripts/third_party_licenses.py` | Collects the licences of all libraries in the app. |

Scripts for testing, used by `build_app.sh`:

| File | Description |
|---|---|
| `scripts/ui-test.sh` | Tests the real app with a real SSH server; each test is a function named `scenario_...`. |
| `scripts/headless.sh` | Runs a command on a hidden desktop with its own settings, keyring and `~/.ssh`. |
| `scripts/test-sshd.sh` | Starts a temporary SSH server with a test user. |
| `scripts/fake-input.py` | Moves the mouse and presses keys on the hidden desktop. |
| `scripts/fake-incus/incus` | Pretends to be Incus, so that tests never touch real containers. |
| `scripts/bench.sh` | Measures start time, memory and output speed. |
| `scripts/test-launcher.sh` | Tests the messages of the start script on systems that cannot run the app. |
| `scripts/test-distros.sh` | Tests each archive in a container of its Linux system. |
| `scripts/test-distro-inside.sh` | The part of that test that runs inside the container. |

## 5. Where to start for common changes

| You want to change | Start here |
|---|---|
| A setting | `src/config/mod.rs` for its value, `src/ui/preferences.rs` for the dialog |
| What is saved for an SSH session | `src/session/mod.rs`, then `src/ui/session_editor.rs` and `src/ssh/arguments.rs` |
| A keyboard shortcut | `src/ui/shortcuts.rs` |
| The main menu | `src/ui/window/menu.rs` |
| The menu of a terminal | `context_menu` in `src/ui/pane.rs` |
| Terminal colours | `src/terminal/palette.rs` |
| Split view or multi-execution | `src/ui/window/split_view.rs`, `src/ui/window/multi_exec.rs` |
| What can be done with containers | `src/incus.rs`, then `src/ui/sidebar/changes.rs` |
| File transfers | `src/sftp/transfer.rs`, then `src/ui/file_panel.rs` |
| Name or version of the app | `app.properties` |
| Supported Linux systems | `scripts/systems.sh`, then `scripts/test-distros.sh` |
| A test of the interface | `scripts/ui-test.sh`; the commands are listed in `src/dev_hooks.rs` |
