<p align="center"><img src="images/icon.svg" alt="mXterm icon" width="120"></p>

<h1 align="center">mXterm: the complete user guide</h1>

<p align="center">
A small, native terminal and SSH client for Linux.
</p>

![The mXterm window: saved sessions on the left, a server's terminal on the right](images/main-window.png)

This guide explains everything the app can do and how to do it. New here? Read
[Quick start](#quick-start) and [A tour of the window](#tour), then come back when you need more.

> All names, servers and files in the pictures are invented.

## 📖 Contents

| | Section | What you learn |
|---|---|---|
| ✨ | [What mXterm can do](#features) | All features at a glance |
| 🚀 | [Quick start](#quick-start) | Install, start, first connection |
| 🧭 | [A tour of the window](#tour) | What each part and button does |
| 📋 | [The main menu](#main-menu) | Where to find every option |
| 💻 | [Working in a terminal](#terminal) | Copy, paste, find, save, text size |
| 📑 | [Tabs, windows and splits](#tabs) | Several terminals in one window |
| 🪟 | [Several tabs at once](#split-view) | Up to four tabs next to each other |
| 📢 | [Type in many terminals at once](#multi-execution) | One command on several servers |
| 🔗 | [SSH sessions](#sessions) | Save servers and connect to them |
| 🗂 | [Folders and search](#folders) | Keep many sessions in order |
| 🔑 | [Passwords and keys](#passwords) | Log in safely |
| 🚇 | [Port forwards, jump hosts and X11](#forwards) | Reach what is behind a server |
| 📁 | [Files on the server](#files) | Upload, download, rename, delete |
| 📦 | [Incus containers](#incus) | Open, start, stop, group and delete |
| 🎨 | [Preferences and themes](#preferences) | Make it yours |
| ⌨ | [All keyboard shortcuts](#shortcuts) | The complete list |
| 💡 | [Tips](#tips) | Useful combinations |
| 🔧 | [If something goes wrong](#trouble) | Messages and what to do |
| 💾 | [Your data, updates and removal](#data) | Where things are kept |

<a id="features"></a>

## ✨ What mXterm can do

| | Feature | In short |
|---|---|---|
| 📑 | **Tabs, windows and splits** | Local shells, servers and containers side by side |
| 🪟 | **Split view** | Up to four tabs visible together |
| 📢 | **Multi-execution** | Type once, and every visible terminal gets it; lock those that should not |
| 🔗 | **Saved SSH sessions** | One double-click to connect, in folders, with search |
| 📥 | **Import** | Takes over the hosts from `~/.ssh/config` |
| 🔑 | **Saved passwords** | Encrypted, and only sent to the server they belong to |
| 📁 | **File panel** | Browse and copy files over the connection that is already open |
| 🚇 | **Port forwards, jump hosts, X11** | Set up once per session |
| 📦 | **Incus containers** | On this computer or on a server, one by one or in groups |
| 🔎 | **Find** | Search in everything the terminal still remembers |
| 💾 | **Save text** | Write everything the terminal still remembers into a file |
| 🎨 | **Light and dark theme** | Or follow the desktop; any font; text size per terminal |

<a id="quick-start"></a>

## 🚀 Quick start

### 1. Install

There is one archive for each of these systems, for 64-bit Intel and AMD processors: Rocky Linux,
AlmaLinux and RHEL 10, Fedora 42, Debian 13, Ubuntu 25.10, Arch Linux and openSUSE Tumbleweed, or
newer versions of them. The app is not installed: it runs from any folder.

```bash
mkdir mxterm && cd mxterm
tar xzf ~/Downloads/mxterm-*-x86_64.tar.gz
./mxterm
```

Keep the files of the archive together. If your system lacks something that the app needs, it says
what and shows the command that installs it.

> 💡 To start it like any other app, open the main menu ☰ and turn on *Show in App Menu*. If you
> move the folder later, turn it off and on again.

### 2. Open a terminal

The app opens with a shell on your own computer. The About window appears for three seconds first;
any key or click closes it.

### 3. Connect to a server

1. Press `Ctrl+Shift+D`, or choose **+** above the list and then *New SSH Session…*
2. Enter the **host**, such as `server.example.com`, and your **user** name.
3. Choose **Save**.
4. Double-click the new entry in the list.

<p><img src="images/add-menu.png" alt="The Add menu above the list" width="380"></p>

The first time, `ssh` asks in the terminal whether you trust the server. Compare the fingerprint if
you can, and type `yes`.

> 💡 Do you already have servers in `~/.ssh/config`? Choose ☰ → *Sessions* → *Import from SSH Config*.

<a id="tour"></a>

## 🧭 A tour of the window

![The window with numbered parts](images/tour.png)

| | Part | What it is for |
|---|---|---|
| **1** | <img src="icons/add.png" alt="" width="22"> Add | New SSH session, Incus connection or folder |
| **2** | Search box | Finds sessions, folders and containers; `Enter` opens the first one |
| **3** | Session list | Everything you saved. Double-click to connect, right-click for the menu |
| **4** | <img src="icons/sidebar.png" alt="" width="22"> Side panel | Shows or hides the session list (`F9`) |
| **5** | <img src="icons/new-tab.png" alt="" width="22"> New tab | A shell on this computer (`Ctrl+Shift+T`) |
| **6** | Tab bar | Click to change, drag to reorder. Icons mark servers and containers |
| **7** | Terminal | Right-click for its menu |
| **8** | <img src="icons/files.png" alt="" width="22"> Files | Shows the files on the server; only there in a server's tab (`Ctrl+Shift+B`) |
| **9** | <img src="icons/split-view.png" alt="" width="22"> Split view | Shows up to four tabs at once (`Ctrl+Shift+G`) |
| **10** | <img src="icons/menu.png" alt="" width="22"> Main menu | The options of the app, with their shortcuts (`F10`) |
| **11** | File panel | The files on the server |

One more button appears in the split view:
<img src="icons/multi-execution.png" alt="keyboard" width="22"> types in all visible
terminals (`Ctrl+Shift+M`).

**Good to know**

- Drag the right edge of the session list to change its width. The app remembers it.
- In a narrow window the session list hides itself to leave room for the terminal. `F9` brings it back.
- When the last terminal ends, the window stays open so that you can choose what to do next.

<p><img src="images/empty.png" alt="The window without open terminals" width="640"></p>

<a id="main-menu"></a>

## 📋 The main menu

Open it with ☰ or `F10`. It holds every option that is not about one single entry, and shows the
keyboard shortcut next to each option that has one. Options that you cannot use right now are grey:
*Reconnect*, for example, while you are connected.

<p><img src="images/main-menu.png" alt="The main menu" width="380"></p>

**Directly in the menu**

| Option | Shortcut | What it does |
|---|---|---|
| New Tab | `Ctrl+Shift+T` | Opens a shell on this computer |
| New Window | `Ctrl+Shift+N` | Opens another window |
| Preferences | `Ctrl+,` | Font, scrollback and what happens at the start |
| Show in App Menu | | Adds the app to your desktop's menu, or removes it |
| Keyboard Shortcuts | `Ctrl+Shift+K` | Lists the shortcuts |
| About mXterm | `F1` | Shows the version |
| Close Window | `Ctrl+Shift+Q` | Closes this window; asks first if something is running |

**In the sub-menus**

| Sub-menu | Option | Shortcut |
|---|---|---|
| **Sessions** | New SSH Session… | `Ctrl+Shift+D` |
| | New Incus Connection… | |
| | New Folder… | |
| | Import from SSH Config | |
| | Delete Saved Passwords… | |
| **Tabs** | Next Tab | `Ctrl+Page Down` |
| | Previous Tab | `Ctrl+Page Up` |
| | Show Several Tabs at Once | `Ctrl+Shift+G` |
| | Type in All Visible Terminals | `Ctrl+Shift+M` |
| | Lock or Unlock This Terminal | `Ctrl+Shift+L` |
| **Terminal** | Split Right | `Ctrl+Shift+E` |
| | Split Down | `Ctrl+Shift+O` |
| | Next Terminal in Tab | `Ctrl+Shift+P` |
| | Reconnect | `Ctrl+Shift+R` |
| | Close Terminal | `Ctrl+Shift+W` |
| **Edit** | Copy | `Ctrl+C` |
| | Paste | `Ctrl+V` |
| | Select All | `Ctrl+Shift+A` |
| | Find… | `Ctrl+Shift+F` |
| | Save Text to File… | `Ctrl+Shift+S` |
| **View** | Show or Hide Sessions | `F9` |
| | Show or Hide Files on the Server | `Ctrl+Shift+B` |
| | Larger Text | `Ctrl++` |
| | Smaller Text | `Ctrl+-` |
| | Normal Text Size | `Ctrl+0` |
| | Theme: Follow System, Light, Dark | |

| | |
|---|---|
| ![Sessions sub-menu](images/menu-sessions.png) | ![Tabs sub-menu](images/menu-tabs.png) |
| ![Terminal sub-menu](images/menu-terminal.png) | ![Edit sub-menu](images/menu-edit.png) |
| ![View sub-menu](images/menu-view.png) | |

Things that belong to one entry are in the menu of that entry: right-click it, or click its
<img src="icons/more.png" alt="three dots" width="20">.

<a id="terminal"></a>

## 💻 Working in a terminal

<p><img src="images/terminal-menu.png" alt="The menu of a terminal" width="560"></p>

| To do this | Do this |
|---|---|
| Copy | Select text with the mouse. It is copied when you release the button |
| Copy text that is already selected | `Ctrl+C`. `Ctrl+Shift+C` works too |
| Paste | `Ctrl+V` or `Shift+Insert`. `Ctrl+Shift+V` works too |
| Select everything | `Ctrl+Shift+A` |
| Save all text to a file | `Ctrl+Shift+S` |
| Clear the screen and the text that has scrolled away | Right-click → *Clear Scrollback* |
| Make the text larger or smaller | `Ctrl` and `+` or `-`, or `Ctrl` with the mouse wheel |
| Normal text size again | `Ctrl+0` |

> **`Ctrl+C` has two uses.** While text is selected, it copies the text and removes the selection. Without
> a selection it stops the running program, as in every terminal. If text is selected and you want to
> stop the program, press it twice.

Selecting text with the mouse replaces what was on the clipboard. Text that you select with
`Ctrl+Shift+A` or find with `Ctrl+Shift+F` is only copied when you press `Ctrl+C`.

`Ctrl+V` always pastes, so programs in the terminal do not get this key. In `vim`, use `Ctrl+Q` to
select a block; in `nano` and `less`, use `Page Down` for the next page.

Each terminal has its own text size, from 30 % to 500 %. A server is told about the new number of
columns, so programs there adapt.

### 💾 Save or clear the text

**To save it**, press `Ctrl+Shift+S`, or right-click and choose *Save Text to File…* It works for SSH
sessions, containers and local shells, also after the connection was lost.

- The file has everything that the terminal still remembers, as plain text without colours. By default
  these are the last 10,000 lines. For longer sessions, raise *Scrollback* in the preferences first.
- It has the text from the moment you pressed the keys. What comes later is not added.
- While a program such as `vim` or `less` uses the whole screen, only that screen is saved. Close the
  program first.

> ⚠️ The file is not encrypted. Look through it before you share it, in case it shows something secret.

**To clear it**, right-click and choose *Clear Scrollback*. The screen and the text that has scrolled away
are gone for good, for this terminal only. Only the line with the cursor stays, at the top, with what you
have typed there. Nothing is sent to the server. Programs that use the whole screen, such as `less`, draw it
again.

### 🔎 Find text

![The find bar](images/find.png)

1. Press `Ctrl+Shift+F` and type. The newest match is selected at once.
2. `Enter` goes to **older** matches, `Shift+Enter` to newer ones. The arrows do the same.
3. `Esc` closes the find bar.

Capital and small letters are treated alike. The box turns red when nothing is found. It searches
the lines the terminal still remembers: 10,000 by default, see [Preferences](#preferences).

<a id="tabs"></a>

## 📑 Tabs, windows and splits

| To do this | Do this |
|---|---|
| New tab on this computer | `Ctrl+Shift+T`; it starts in the folder of the current local shell |
| Next or previous tab | `Ctrl+Tab`, `Ctrl+Shift+Tab`, or `Ctrl+Page Down` and `Ctrl+Page Up` |
| Go to tab 1 to 9 | `Alt+1` to `Alt+9`; `Alt+0` is tab 10 |
| Reorder tabs | Drag a tab in the tab bar |
| Move a tab to another window | Drag it into the other window's tab bar |
| New window | `Ctrl+Shift+N` |
| Close a tab | Its ✕, or `Ctrl+Shift+W` if it has only one terminal |
| Close the window | `Ctrl+Shift+Q` |

If something is still running, the app asks before it closes. An open connection counts as running.

Open the same server twice and the tabs get numbers: *Web (1)* and *Web (2)*. A tab keeps its number
until it is the only one left.

### Split one tab

![A tab with three terminals, in the dark theme](images/split-panes.png)

| To do this | Shortcut |
|---|---|
| Add a terminal on the right | `Ctrl+Shift+E` |
| Add a terminal below | `Ctrl+Shift+O` |
| Go to the next terminal in the tab | `Ctrl+Shift+P` |
| Close this terminal | `Ctrl+Shift+W` |

Drag the lines between terminals to change their sizes. In a server's tab, each new terminal is
another shell on **the same server**. It reuses the connection, so there is normally no second login.

<a id="split-view"></a>

## 🪟 Several tabs at once

A split adds terminals to *one* tab. The **split view** shows *different* tabs together, such as
three servers and your own computer.

![Four tabs in the split view](images/split-view.png)

Open at least two tabs, then press `Ctrl+Shift+G` or click
<img src="icons/split-view.png" alt="the grid button" width="22">. Do it again to go back.

- **Layout:** two tabs are side by side. Three or four use two rows.
- **The coloured title** marks the tab that has the keyboard. Click a terminal to select it.
- **Order:** the same as in the tab bar. Drag a tab there and its terminal moves too.
- **Sizes:** drag the lines between the terminals.
- **More than four tabs?** Click one in the tab bar. If it is not visible, it takes the last place.

<a id="multi-execution"></a>

## 📢 Type in many terminals at once

Update four servers with one command: in *multi-execution*, what you type or paste goes to every
visible terminal.

![Multi-execution: three terminals get the text, the locked one does not](images/multi-execution.png)

1. Turn on the [split view](#split-view).
2. Press `Ctrl+Shift+M` or click <img src="icons/multi-execution.png" alt="the keyboard button" width="22">.
   The titles turn **orange**.
3. Type. Every terminal with an orange title gets it, key by key.
4. Press `Ctrl+Shift+M` again **before** you type something for only one of them.

### 🔒 Leave some out

Click the lock in a title, or press `Ctrl+Shift+L` for the selected terminal.

| | State | What it gets |
|---|---|---|
| <img src="icons/unlocked.png" alt="open lock" width="26"> | Unlocked, orange title | Everything you type or paste |
| <img src="icons/locked.png" alt="closed lock" width="26"> | Locked, no orange title | Nothing, even while it is selected |

- If you select a locked terminal and type, the text goes to the unlocked ones. You can still select
  and copy text in the locked one.
- The last unlocked terminal cannot be locked.
- A lock belongs to its tab. It stays when you move tabs, resize the window or turn this off and on.

> 🛡 **It turns itself off** when you leave the split view, and when another terminal joins or
> reconnects. The new one might ask for a password, which must not end up in the others.

<a id="sessions"></a>

## 🔗 SSH sessions

A session remembers how to reach a server.

### Create or change one

Press `Ctrl+Shift+D` for a new one. For an existing one, right-click it and choose *Edit…*

<p><img src="images/session-editor.png" alt="The session editor" width="480"></p>

| Field | What to enter |
|---|---|
| **Host** | A name, an address, or an alias from `~/.ssh/config`. The only field you must fill in |
| **User** | Your name on the server. Empty: what `ssh` would use |
| **Port** | Empty: 22, or what your SSH config says |
| **Name** | What the list shows. Empty: the host |
| **Folder** | Such as `Work/Web`. The folder button offers existing ones |
| **Password** | Saved encrypted. Leave it empty to be asked each time |
| **Private key file** | Only if `ssh` does not find your key by itself |
| **Jump host** | See [Jump hosts](#jump-hosts) |
| **Port Forwards**, **X11 Forwarding** | See [Port forwards, jump hosts and X11](#forwards) |

Do not write `user@host` in *Host*: the user has its own field.

### Use one

<p><img src="images/session-menu.png" alt="The menu of a session" width="380"></p>

| To do this | Do this |
|---|---|
| Connect | Double-click it, or select it and press `Enter` |
| Copy it as a start for a new one | *Duplicate*. The saved password is not copied |
| See the containers on that server | *Show Incus Containers…*, see [Incus](#incus) |
| Delete it | *Delete…*. Its saved password goes too |

### Import from your SSH config

☰ → *Sessions* → *Import from SSH Config* adds a session for each `Host` in `~/.ssh/config` and the
files it includes. Patterns such as `*.example.com` and hosts you already have are skipped.
Everything else in that file keeps working, because `ssh` itself reads it when you connect.

### When the connection is lost

![The notice after a lost connection](images/disconnected.png)

Press `Ctrl+Shift+R` or click **Reconnect**. The old text stays, so you can still read and copy it.
If you leave the server with `exit`, the terminal closes instead.

### This Computer

On its first start, the app adds a session for your own computer. It connects over SSH, so it needs
a running SSH server (`sshd`). You do not need it for local shells: *New Tab* opens those. Delete it
if you like; it does not come back.

<a id="folders"></a>

## 🗂 Folders and search

| To do this | Do this |
|---|---|
| New folder | **+** → *New Folder…*. `Work/Web` creates a folder in a folder |
| Move something | Drag it onto a folder, or below the list for the top level |
| Open or close a folder | Click it |
| Rename or move a folder | Right-click it → *Rename or Move…* and change its path |
| Delete a folder | Right-click it → *Delete…*. What is in it moves one level up |

When the last entry leaves a folder, the folder disappears. A new, empty folder stays.

<p><img src="images/search.png" alt="Searching for web" width="380"></p>

**Search** looks at the names, users, addresses and folders of sessions, and at the names and groups of
containers that were already listed. `Enter` opens the first match.

<a id="passwords"></a>

## 🔑 Passwords and keys

**Keys are the best choice.** If `ssh server` works in a terminal without a password, it works in the
app too. Your SSH agent and key files are used as usual. A key's passphrase is asked for in the terminal.

**To save a password**, type it in the session editor. After that:

- 🔒 It is stored encrypted on your computer. The key for it is in your desktop's keyring, which
  opens when you log in.
- 🎯 It is only sent when `ssh` asks for exactly the user and host it was saved for.
- 1️⃣ It is sent once per connection. If it is wrong, you type the right one yourself, so the app does not
  lock your account.
- ✂ If you change the host, user or port of the session, the password is forgotten. Enter it again.

| To do this | Do this |
|---|---|
| Replace a password | *Edit…*, then type the new one |
| Remove one password | *Edit…*, then turn on *Forget Saved Password* |
| Remove all of them | ☰ → *Sessions* → *Delete Saved Passwords…*. The sessions stay |

> Saving passwords needs a keyring service. GNOME has one; elsewhere, install `gnome-keyring`.

<a id="forwards"></a>

## 🚇 Port forwards, jump hosts and X11

<p><img src="images/session-editor-forwards.png" alt="Port forwards in the session editor" width="480"></p>

### Port forwards

Click **+** next to *Port Forwards* in the session editor. They work while the session's tab is open.

| Type | What it does | Example | Result |
|---|---|---|---|
| **Local** | A port **here** leads to something the server can reach | `8080` → `localhost:80` | `http://localhost:8080` shows the server's website |
| **Remote** | A port **on the server** leads to something here | `9000` → `localhost:3000` | The server's port 9000 reaches your app on port 3000 |
| **SOCKS** | A proxy **here** through the server | `1080` | A browser with the SOCKS proxy `localhost:1080` goes out through the server |

- The first field is a port, or an address and a port such as `127.0.0.1:8080`.
- The second is always `host:port`. Write IPv6 addresses in brackets: `[::1]:80`.

<a id="jump-hosts"></a>

### Jump hosts

If a server can only be reached through another one, enter that one as *Jump host*, such as
`alex@gateway.example.com` or `alex@gateway.example.com:2222`. For several, separate them with commas.

### X11 forwarding

Turn it on to see the server's graphical programs on your screen. It needs `xauth` here and on the server.

> ⚠ Only use it with servers you trust. Their programs can watch and control your other X11 windows.

<a id="files"></a>

## 📁 Files on the server

In a server's tab, press `Ctrl+Shift+B` or click <img src="icons/files.png" alt="the files button" width="22">.

![The file panel next to the terminal](images/files.png)

| Button | What it does |
|---|---|
| <img src="icons/up.png" alt="" width="24"> | Goes to the parent folder |
| <img src="icons/home.png" alt="" width="24"> | Goes to your home folder |
| Path | Shows where you are. Type another folder and press `Enter` |
| <img src="icons/refresh.png" alt="" width="24"> | Reads the folder again |
| <img src="icons/new-folder.png" alt="" width="24"> | Creates a folder |
| <img src="icons/upload.png" alt="" width="24"> | Uploads files that you choose |

| To do this | Do this |
|---|---|
| Open a folder | Double-click it |
| Download a file | Double-click it, then choose where to put it |
| Download several files or a folder | Select them with `Ctrl` or `Shift`, right-click, *Download…* |
| Upload files or folders | **Drag them** from your file manager into the panel |
| Rename, delete or copy the path | Right-click |

<p><img src="images/file-menu.png" alt="The menu of a file" width="640"></p>

- Progress is shown at the bottom. You can start more transfers; they wait for their turn.
- The ✕ there cancels the running transfer **and** those that are waiting. A cancelled download leaves the
  file you had before as it was.
- The app asks before it replaces files. Folders with the same name are merged.
- *Delete* on the server is **permanent**: there is no trash.
- Hidden files, whose names start with a dot, are shown.

> The file panel is for SSH sessions, not for local tabs or containers.

<a id="incus"></a>

## 📦 Incus containers

[Incus](https://linuxcontainers.org/incus/) runs containers and virtual machines. The app lists them and
opens shells in them, on this computer or on a server.

![Containers in groups, and a shell in one of them](images/incus.png)

### Connect

1. Choose **+** → *New Incus Connection…*. For a server, right-click its session and choose
   *Show Incus Containers…* instead.
2. Choose where Incus runs. The name is optional.
3. Choose **Save**. The app tries `incus list` there first and tells you if it does not work.
4. Click the new entry to see the containers.

<p><img src="images/incus-editor.png" alt="A new Incus connection" width="440"></p>

Your user must be allowed to run `incus` without `sudo`, as members of the group `incus-admin` are. The app
shows the default project.

### Use

🟢 is running, 🔴 is not.

| To do this | Do this |
|---|---|
| Open a shell | Double-click a running container, or press `Enter`. It needs `bash` inside |
| Start or stop | `Ctrl+S`, or right-click |
| Delete | `Delete`, or right-click. The app always asks first |
| Read the list again | Right-click the connection → *Refresh* |
| Select several | `Ctrl` or `Shift` and click, then use the keys or the menu for all of them |

<p><img src="images/container-menu.png" alt="The menu for two selected containers" width="460"></p>

- With several selected, `Ctrl+S` follows the container that has the keyboard: if it is running, the running
  ones are stopped. Otherwise the others are started.
- They are handled one after the other, with a pause of a second. Closing the window cancels the rest.
- Stopping asks the container to shut down and gives up after a minute. Nothing is forced.
- The list does not update by itself when something changes outside the app. Use *Refresh*.

<p><img src="images/container-delete.png" alt="The question before a container is deleted" width="340"></p>

> ⚠ Deleting a container also deletes its files and snapshots. This cannot be undone. `Enter` chooses
> *Cancel* here, so that you cannot delete one by accident.

### Groups

Groups keep related containers together. They only exist in this app; the containers do not change.

| To do this | Do this |
|---|---|
| New group | Select containers, press `Ctrl+G` and enter a name |
| Add to a group | Drag them onto it, or right-click → *Move to Group* |
| Take out of a group | Drag them onto the connection, or *Remove from Group* |
| Start or stop all of them | Right-click the group → *Start All* or *Stop All* |
| Rename or remove the group | Right-click it |

<p><img src="images/group-menu.png" alt="The menu of a group" width="460"></p>

<a id="preferences"></a>

## 🎨 Preferences and themes

Press `Ctrl+,`. Changes apply at once to all open terminals.

<p><img src="images/preferences.png" alt="The preferences" width="560"></p>

| Setting | What it does | Default |
|---|---|---|
| **Font** | Font and size of all terminals. The arrow brings back the default | Red Hat Mono 14 |
| **Scrollback** | How many lines each terminal remembers, from 100 to 1,000,000 | 10,000 |
| **Show About Window** | Shows it for three seconds when the app starts | On |

**Theme:** ☰ → *View* → *Follow System*, *Light* or *Dark*. The terminal colours change with it.

![The dark theme](images/main-window-dark.png)

<a id="shortcuts"></a>

## ⌨ All keyboard shortcuts

Press `Ctrl+Shift+K` in the app to see most of them; the numbers at the bottom of that window lead to its
second page. The shortcuts cannot be changed.

### Tabs and windows

| Shortcut | What it does |
|---|---|
| `Ctrl+Shift+T` | New tab |
| `Ctrl+Shift+N` | New window |
| `Ctrl+Shift+Q` | Close the window |
| `Ctrl+Shift+D` | New SSH session |
| `Ctrl+Tab` or `Ctrl+Page Down` | Next tab |
| `Ctrl+Shift+Tab` or `Ctrl+Page Up` | Previous tab |
| `Alt+1` … `Alt+9`, `Alt+0` | Go to tab 1 to 9, or 10 |
| `F9` | Show or hide the session list |
| `Ctrl+Shift+B` | Show or hide the files on the server |

### Many terminals

| Shortcut | What it does |
|---|---|
| `Ctrl+Shift+G` | Show several tabs at once |
| `Ctrl+Shift+M` | Type in all visible terminals |
| `Ctrl+Shift+L` | Lock or unlock the selected terminal, while the above is on |
| `Ctrl+Shift+E` | Split right |
| `Ctrl+Shift+O` | Split down |
| `Ctrl+Shift+P` | Next terminal in the tab |

### Terminal

| Shortcut | What it does |
|---|---|
| `Ctrl+C` | Copy the selected text. Without a selection, stop the running program |
| `Ctrl+Shift+C` | Copy, too. It never stops a program |
| `Ctrl+V`, `Shift+Insert` or `Ctrl+Shift+V` | Paste |
| `Ctrl+Shift+A` | Select all |
| `Ctrl+Shift+F` | Find |
| `Ctrl+Shift+S` | Save the text to a file |
| `Enter`, `Shift+Enter`, `Esc` | In the find bar: older match, newer match, close |
| `Ctrl++` or `Ctrl+=` | Larger text |
| `Ctrl+-` | Smaller text |
| `Ctrl+0` | Normal text size |
| `Ctrl` + mouse wheel | Text size of the terminal under the pointer |
| `Ctrl+Shift+R` | Reconnect, when the connection is lost |
| `Ctrl+Shift+W` | Close the terminal |

### Session list

| Shortcut | What it does |
|---|---|
| `Enter` | Connect, open a shell, or open a folder |
| `Ctrl+S` | Start or stop the selected containers |
| `Ctrl+G` | Move the selected containers to a new group |
| `Delete` | Delete the selected containers, after a question |

### App

| Shortcut | What it does |
|---|---|
| `F10` | Main menu |
| `Ctrl+,` | Preferences |
| `Ctrl+Shift+K` | List of keyboard shortcuts |
| `F1` | About mXterm |

<p><img src="images/shortcuts.png" alt="The list of shortcuts in the app" width="640"></p>

<a id="tips"></a>

## 💡 Tips

- **Connect without the mouse wandering:** click the search box, type part of the name, press `Enter`.
- **Same command on four servers:** open them, `Ctrl+Shift+G`, `Ctrl+Shift+M`, type.
- **Read a log while you work:** `Ctrl+Shift+E` gives you a second shell on the same server.
- **Get a path into the terminal:** right-click a file in the file panel → *Copy Path*, then `Ctrl+V`.
- **Many similar servers:** set up one session, then *Duplicate* it and change the host.
- **A website only the server can see:** a *Local* port forward, then open `localhost` in your browser.
- **Small text on a big screen:** `Ctrl` and the mouse wheel for one terminal, *Preferences* for all.

<a id="trouble"></a>

## 🔧 If something goes wrong

| What you see | What it means and what to do |
|---|---|
| The app does not start and names a missing library | Run the command it shows, then start it again |
| *needs a graphical desktop* | It was started without one, for example over SSH. Start it on your desktop |
| *Connection refused* in the terminal | The server's address is right, but no SSH server answers. Check the port |
| **Could Not Connect** | A field is not valid or `ssh` could not start. The terminal shows the reason |
| **Disconnected** | The connection was lost. Press `Ctrl+Shift+R` |
| **Could Not Open a Shell** | The container has no `bash`, or it is not running |
| You are asked for a password you have saved | It was wrong, the server asks in an unusual way, or a jump host asks for the same user and host. Type it in the terminal |
| All saved passwords are gone after a new computer or keyring | The key was in the old keyring. Enter the passwords again; the sessions are still there |
| *Files Are Not Available* | The panel shows the reason. Choose *Reconnect* in it |
| *Incus Is Not Available* | Run `incus list` in a terminal there. It must work without `sudo` |
| *Session Is in Use* | An Incus connection uses that session. Delete or change that connection first |
| *Settings Could Not Be Read* | The settings file is damaged or from a newer version. It is left untouched, and changes are not saved until it is repaired |
| A shortcut does nothing | A dialog may be open, or your desktop uses the same keys |
| *Type in All Visible Terminals* is grey | Turn on the split view first |

<a id="data"></a>

## 💾 Your data, updates and removal

| What | Where |
|---|---|
| Sessions, folders, groups and preferences | `~/.config/com.oramad.mXterm/config.toml` |
| Saved passwords, encrypted | `~/.config/com.oramad.mXterm/vault.bin` |
| The key for the passwords | Your desktop's keyring |
| Keys, known hosts and SSH options | `~/.ssh`, as for `ssh` itself |

**Move to another computer:** copy `config.toml` to the same place there while the app is closed. Enter
saved passwords again, because their key stays in the old keyring.

**Update:** close the app and replace its files with those of the new archive.

**Remove everything:**

1. Turn off ☰ → *Show in App Menu*.
2. Choose ☰ → *Sessions* → *Delete Saved Passwords…*
3. Close the app. Delete its files and the folder `~/.config/com.oramad.mXterm`.

**Which version do I have?** Press `F1`.

<p><img src="images/about.png" alt="The About window" width="300"></p>

**Command line:** `./mxterm --version` shows the version and `./mxterm --help` a short help. Starting the app
while it is running brings its window to the front.
