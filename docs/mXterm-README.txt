mXterm
======

A small, native terminal and SSH client for Linux. Version 1.0.0.

This is the short version. The complete user guide, mXterm-app-details.md, has
pictures, all details and help with problems.


What it can do
--------------

- Terminals: tabs, windows, and several terminals in one tab.
- SSH sessions: saved in folders, with search. Double-click to connect.
- Split view: up to four tabs next to each other.
- Multi-execution: type once, and all visible terminals get it. Lock those
  that should not.
- Files: browse, upload, download, rename and delete files on a server.
- Connections: port forwards, jump hosts and X11 forwarding, saved with each
  session.
- Passwords: stored encrypted, and only sent to the user and host they were
  saved for.
- Incus containers: open, start, stop, group and delete them, here or on a
  server.
- Look: light and dark theme, any font, text size for each terminal.


Start
-----

It runs on 64-bit Intel and AMD computers with Rocky Linux, AlmaLinux or
RHEL 10, Fedora 42, Debian 13, Ubuntu 25.10, Arch Linux or openSUSE Tumbleweed,
or newer versions of them.

Unpack the archive for your system into a folder of its own and start the app:

    mkdir mxterm && cd mxterm
    tar xzf ~/Downloads/mxterm-*-x86_64.tar.gz
    ./mxterm

If something is missing, the app shows the command that installs it. To start
it from your desktop's menu, turn on "Show in App Menu" in the main menu (the
button with three lines, or F10).


Connect to a server
-------------------

1. Press Ctrl+Shift+S.
2. Enter the host and your user name, then choose "Save".
3. Double-click the new entry in the list on the left.

To take over servers from ~/.ssh/config, open the main menu and choose
"Sessions", then "Import from SSH Config".


Common tasks
------------

  Find a session               Type in the search box; Enter opens the first
                               match
  Sort sessions into folders   Drag them onto a folder
  Change or delete an entry    Right-click it
  Show the files on a server   Ctrl+Shift+B in its tab
  Upload                       Drag files from your file manager into the file
                               panel
  Download                     Double-click a file in the panel
  Run a command on several     Open them, press Ctrl+Shift+G, then
  servers                      Ctrl+Shift+M, and type
  Leave one terminal out       Click the lock in its title
  of that
  Show Incus containers        The + button above the list, then "New Incus
                               Connection..."
  Change the theme             Main menu, then "View"

Note: turn multi-execution off with Ctrl+Shift+M before you type something for
only one terminal.


Most useful shortcuts
---------------------

  Ctrl+Shift+T    New tab
  Ctrl+Shift+N    New window
  Ctrl+Tab        Next tab
  Ctrl+Shift+E    Split right
  Ctrl+Shift+O    Split down
  Ctrl+Shift+W    Close the terminal
  Ctrl+Shift+C    Copy
  Ctrl+Shift+V    Paste
  Ctrl+Shift+F    Find
  Ctrl and +      Larger text
  Ctrl and -      Smaller text
  Ctrl+0          Normal text size
  Ctrl+Shift+R    Reconnect after a lost connection
  F9              Show or hide the session list
  F10             Main menu, with nearly every option and its shortcut
  Ctrl and ,      Preferences
  Ctrl+Shift+K    List of shortcuts

All of them are in mXterm-app-details.md, under "All keyboard shortcuts".


Good to know
------------

- ssh makes the connections, so your keys, agent and ~/.ssh/config work as
  usual.
- Saving passwords needs a keyring service, such as gnome-keyring.
- Deleting files on a server or containers cannot be undone. The app asks
  first.
- Settings and sessions are in ~/.config/com.oramad.mXterm/.
- To update, close the app and replace its files with the new ones.

More help is in mXterm-app-details.md, under "If something goes wrong" and
"Your data, updates and removal".
