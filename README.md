# mXterm

A small, native terminal and SSH client for Linux. Version 1.0.0.

<p><img src="docs/images/about.png" alt="The About window" width="300"></p>

This is the short version. The [complete user guide](docs/mXterm-app-details.md) has pictures, all details
and help with problems.

## What it can do

- **Terminals:** tabs, windows, and several terminals in one tab.
- **SSH sessions:** saved in folders, with search. Double-click to connect.
- **Split view:** up to four tabs next to each other.
- **Multi-execution:** type once, and all visible terminals get it. Lock those that should not.
- **Files:** browse, upload, download, rename and delete files on a server.
- **Connections:** port forwards, jump hosts and X11 forwarding, saved with each session.
- **Passwords:** stored encrypted, and only sent to the user and host they were saved for.
- **Incus containers:** open, start, stop, group and delete them, here or on a server.
- **Look:** light and dark theme, any font, text size for each terminal.

## Start

It runs on 64-bit Intel and AMD computers with Rocky Linux, AlmaLinux or RHEL 10, Fedora 42, Debian 13,
Ubuntu 25.10, Arch Linux or openSUSE Tumbleweed, or newer versions of them.

Unpack the archive for your system into a folder of its own and start the app:

```bash
mkdir mxterm && cd mxterm
tar xzf ~/Downloads/mxterm-*-x86_64.tar.gz
./mxterm
```

If something is missing, the app shows the command that installs it. To start it from your desktop's
menu, turn on *Show in App Menu* in the main menu (☰).

## Connect to a server

1. Press `Ctrl+Shift+S`.
2. Enter the host and your user name, then choose *Save*.
3. Double-click the new entry in the list on the left.

To take over servers from `~/.ssh/config`, choose ☰ → *Sessions* → *Import from SSH Config*.

## Common tasks

| To do this | Do this |
|---|---|
| Find a session | Type in the search box; `Enter` opens the first match |
| Sort sessions into folders | Drag them onto a folder |
| Change or delete an entry | Right-click it |
| Show the files on a server | `Ctrl+Shift+B` in its tab |
| Upload | Drag files from your file manager into the file panel |
| Download | Double-click a file in the panel |
| Run a command on several servers | Open them, press `Ctrl+Shift+G`, then `Ctrl+Shift+M`, and type |
| Leave one terminal out of that | Click the lock in its title |
| Show Incus containers | **+** → *New Incus Connection…* |
| Change the theme | ☰ → *View* |

> Turn multi-execution off with `Ctrl+Shift+M` before you type something for only one terminal.

## Most useful shortcuts

| Shortcut | What it does |
|---|---|
| `Ctrl+Shift+T` | New tab |
| `Ctrl+Shift+N` | New window |
| `Ctrl+Tab` | Next tab |
| `Ctrl+Shift+E` / `Ctrl+Shift+O` | Split right / down |
| `Ctrl+Shift+W` | Close the terminal |
| `Ctrl+Shift+C` / `Ctrl+Shift+V` | Copy / paste |
| `Ctrl+Shift+F` | Find |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | Larger / smaller / normal text |
| `Ctrl+Shift+R` | Reconnect after a lost connection |
| `F9` | Show or hide the session list |
| `F10` | Main menu, with nearly every option and its shortcut |
| `Ctrl+,` | Preferences |
| `Ctrl+Shift+K` | List of shortcuts |

All of them are in the [guide](docs/mXterm-app-details.md#shortcuts).

## Good to know

- `ssh` makes the connections, so your keys, agent and `~/.ssh/config` work as usual.
- Saving passwords needs a keyring service, such as `gnome-keyring`.
- Deleting files on a server or containers cannot be undone. The app asks first.
- Settings and sessions are in `~/.config/com.oramad.mXterm/`.
- To update, close the app and replace its files with the new ones.

More help: [If something goes wrong](docs/mXterm-app-details.md#trouble) ·
[Your data, updates and removal](docs/mXterm-app-details.md#data)
