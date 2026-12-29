# mXterm test results and performance

Measured on 26 December 2026.

## Contents

1. [Summary](#1-summary)
2. [How it was measured](#2-how-it-was-measured)
3. [Performance](#3-performance)
4. [Test results](#4-test-results)
5. [What these results do not show](#5-what-these-results-do-not-show)
6. [Run it yourself](#6-run-it-yourself)

## 1. Summary

**All 153 tests passed.** None failed and none was skipped.

> The menus, two dialogs, copying, pasting, and saving and clearing the text were changed or added after
> this run. All tests were repeated with them on 29 December 2026. The speed measurements, and the times
> of the tests, are from before.

| Tests | Passed | Time |
|---|---|---|
| Single functions of the code | 54 of 54 | Under 1 second |
| The real app, used like a person would | 71 of 71 | About 80 seconds |
| Messages on systems that cannot run the app | 19 of 19 | 13 seconds |
| The finished archives on 9 Linux systems | 9 of 9 | 46 seconds |

Formatting, code quality, known vulnerabilities and licence texts were checked too, without any
complaint.

**The app is small and fast:**

| | Result |
|---|---|
| Start until the window is visible | **0.1 seconds** (0.24 to 0.26 for the first start) |
| Memory with one terminal | **14.5 MB** |
| Memory for each further tab | **0.3 MB** |
| Memory lost by opening and closing tabs | **Less than 1 KB per tab** |
| Showing a text file of 500 MB | **6.2 seconds**, about 81 MB per second |
| Processor use when nothing happens | **0.06 %** of one core |
| Opening an SSH session with a key | **0.19 seconds** until the prompt appears |
| Copying a file of 300 MB over SSH | **0.5 seconds** up, **0.4 seconds** down |
| Size of the program | **2.1 MB**; the download is 1 MB |

The SSH server was on the same computer. Over a real network, the network sets the speed.

## 2. How it was measured

| | |
|---|---|
| **Processor** | Intel Core i5-11500, 6 cores, 12 threads |
| **Memory** | 62 GB |
| **System** | Rocky Linux 10 |
| **Display** | A hidden desktop, so nothing appeared on the screen |
| **Repeated** | Every performance measurement ran three times |

- Unless stated otherwise, the results are the **median**: the middle one of the three.
- The computer was doing nothing else during the performance measurements.
- The measured program has the same code as the release, plus the remote control for the
  tests. It is optimised a little less than the release.
- For memory, 1 MB is 1024 KB. For files, 1 MB is a million bytes.

> **The full build runs all the tests, but not the performance measurements.** Those have a command of
> their own: `scripts/build_app.sh bench`

## 3. Performance

### Starting the app

Time from the command until the first picture of the window. The target is under 300 ms.

| Start | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| First | 261 ms | 238 ms | 239 ms |
| Second | 95 ms | 98 ms | 97 ms |
| Third | 94 ms | 95 ms | 95 ms |
| Fourth | 98 ms | 95 ms | 96 ms |
| Fifth | 95 ms | 95 ms | 96 ms |

**Every start met the target.** The first one of each run takes longer, because the hidden desktop
has just started as well. Directly after switching on a computer, it can take longer still.

### Memory

This is the memory that only mXterm uses. The programs in its terminals, such as the shell, are
not included.

| Situation | Run 1 | Run 2 | Run 3 | Median |
|---|---|---|---|---|
| One tab | 14,872 KB | 14,828 KB | 14,636 KB | **14.5 MB** |
| Six tabs | 16,472 KB | 16,436 KB | 16,300 KB | **16.1 MB** |

Five more tabs need only 1.6 MB together.

Other tools may show a larger number, because they also count libraries that other programs share:

| How it is counted | One tab |
|---|---|
| Only mXterm's own memory ("private") | 14.5 MB |
| With its share of the shared libraries ("PSS") | 19.7 MB |
| With all shared libraries in full ("RSS", as in `top`) | 55.0 MB |

### Memory leaks

One hundred tabs are opened and closed again. If the app forgot to free something, memory would
keep growing.

| After | Run 1 | Run 2 | Run 3 |
|---|---|---|---|
| 20 tabs | 15,408 KB | 15,076 KB | 15,376 KB |
| 100 tabs | 15,436 KB | 15,108 KB | 15,440 KB |
| **Growth for 80 tabs** | **28 KB** | **32 KB** | **64 KB** |

**No sign of a leak.** The growth is less than 1 KB per tab, and all closed terminals were gone. Another
test opens and closes dialogs and a window, and checks that nothing of them stays in memory.

### A lot of output

A text file of 500 MB with 5 million lines is shown with `cat`.

| | Run 1 | Run 2 | Run 3 | Median |
|---|---|---|---|---|
| Time | 6.40 s | 6.15 s | 6.19 s | **6.19 s** |
| Longest time without a reaction | 127 ms | 35 ms | 35 ms | **35 ms** |
| Additional memory afterwards | 3,336 KB | 2,692 KB | 2,956 KB | **2.9 MB** |

The app stays usable meanwhile. In one run there was a single pause of 127 ms, which is just
noticeable.

### Doing nothing

An open window with one terminal used **3 ms** of processor time in 5 seconds, in all three runs.
That is 0.06 % of one core, so it hardly affects the battery of a laptop.

### SSH and files

| | Run 1 | Run 2 | Run 3 | Median |
|---|---|---|---|---|
| Open a session with a key, until the prompt | 186 ms | 186 ms | 186 ms | **186 ms** |
| Open a second terminal in the same tab | 61 ms | 61 ms | 60 ms | **61 ms** |
| Upload 300 MB | 530 ms | 528 ms | 537 ms | **530 ms** (about 570 MB/s) |
| Download 300 MB | 360 ms | 418 ms | 343 ms | **360 ms** (about 830 MB/s) |
| Additional memory after both | 3,352 KB | 3,324 KB | 624 KB | **3.2 MB** |

- A second terminal opens faster, because it uses the existing connection.
- Copying needs little memory, because the file is copied in small blocks. The copy was
  compared with the original and was identical.
- The two times for opening are accurate to about 20 ms.

## 4. Test results

### The real app, used like a person would

These 71 tests start the real app and use it with a real SSH server. The name in the last
column runs a single test; see [section 6](#6-run-it-yourself).

#### Tabs, windows and dialogs: 24 passed

| What was tested | Name |
|---|---|
| Tabs open, split and close | `tabs_and_splits` |
| Closed dialogs and windows leave nothing in memory | `dialogs_and_windows_are_freed` |
| Tabs with the same connection are numbered | `tabs_with_the_same_connection_are_numbered` |
| The window stays open without tabs, and new ones can be opened | `window_stays_without_tabs` |
| Starting the app again shows the window that is already open | `starting_it_again_shows_the_same_window` |
| The title names the connection | `title_names_the_connection` |
| Selecting with the mouse copies, and `Ctrl+C` copies or stops the program | `copy_with_mouse_and_ctrl_c` |
| `Ctrl+V` and `Shift+Insert` paste, also in several terminals at once | `paste_with_ctrl_v_and_shift_insert` |
| Only the mouse copies by itself, not selecting all or a click in a program | `only_the_mouse_copies_by_itself` |
| In a text field, the keys for copying and pasting belong to that field | `text_fields_keep_their_keys` |
| All text is saved to a file, also what has scrolled away | `text_is_saved_to_a_file` |
| Saving can be cancelled, works after a lost connection, and explains a failure | `saving_text_can_be_cancelled_or_fail` |
| Clearing the scrollback also clears the screen, but keeps the prompt | `scrollback_is_cleared` |
| Clearing leaves the other terminals alone | `clearing_leaves_other_terminals_alone` |
| Text size changes with the mouse wheel | `text_size_with_the_mouse_wheel` |
| The side panel can be made wider and narrower | `sidebar_can_be_resized` |
| The About window appears at the start and closes by itself | `about_is_shown_at_the_start` |
| The About window is in the middle of the screen, whatever the size of the main window | `about_is_in_the_middle_of_the_screen` |
| Every option of the main menu works, and so do its shortcuts | `main_menu_and_its_shortcuts` |
| `Ctrl+Shift+D` opens a new SSH session | `the_moved_shortcut_opens_a_new_session` |
| F1 opens the About window only once | `f1_shows_about_once` |
| Several dialogs open and close in the right order | `popups_stack_and_close` |
| The list of keyboard shortcuts opens without warnings | `shortcuts_window_has_no_warnings` |
| The entry in the desktop's app menu can be added and removed | `app_menu_entry` |

#### Split view and multi-execution: 14 passed

| What was tested | Name |
|---|---|
| The split view shows the right tabs | `split_view_follows_the_tabs` |
| It keeps the order of the tabs | `split_view_has_the_order_of_the_tabs` |
| It works with mouse and keyboard | `split_view_with_mouse_and_keyboard` |
| Typed text reaches all visible terminals | `multi_execution_reaches_all_visible_terminals` |
| The same with real key presses | `multi_execution_with_the_keyboard` |
| Locked terminals receive nothing | `multi_execution_leaves_out_locked_views` |
| Copying in a locked terminal does not stop programs in the others | `copy_and_paste_in_a_locked_terminal` |
| Disconnected terminals are left out | `multi_execution_leaves_out_disconnected_terminals` |
| Terminals are locked and unlocked with the mouse | `views_are_locked_with_the_mouse` |
| Locks below a divider can be clicked | `the_locks_below_the_divider_can_be_clicked` |
| Locks next to a divider can be clicked | `locks_next_to_the_dividers_can_be_clicked` |
| After locking, the keyboard goes back to the terminals | `locking_returns_the_keyboard_to_the_terminals` |
| The last unlocked terminal cannot be locked | `the_last_unlocked_view_cannot_be_locked` |
| Locked terminals stay locked when tabs are moved or the window is resized | `locked_views_get_no_keys_when_moved_or_resized` |

#### SSH, passwords and files: 16 passed

| What was tested | Name |
|---|---|
| Login with a key | `key_login` |
| Login with a saved password, which is not readable on the disk | `saved_password` |
| The same with another way that servers ask for passwords | `saved_password_keyboard_interactive` |
| A wrong saved password is sent only once | `wrong_saved_password_is_offered_once` |
| A password is never sent to another login | `password_is_not_sent_elsewhere` |
| A password is not visible to other programs | `password_is_not_exposed` |
| If the key in the keyring is lost, the password file is kept | `lost_keyring_keeps_the_vault` |
| Reconnecting after a lost connection | `dropped_connection_and_reconnect` |
| Closing the window ends all connections | `closing_the_window_disconnects` |
| The server learns the new size when the text size changes | `text_size_over_ssh` |
| Port forwarding carries a web page | `port_forward` |
| X11 forwarding works, and only where it is turned on | `x11_forwarding` |
| Uploading and downloading a large file | `file_panel` |
| Copying stops cleanly when the connection is lost | `files_stop_cleanly_when_disconnected` |
| Files work if the server refuses to share the connection | `files_with_connection_sharing_refused` |
| Failed connections are explained, and harmful host names are refused | `failures_are_shown` |

#### Settings and saved sessions: 5 passed

| What was tested | Name |
|---|---|
| The theme is saved without losing sessions | `theme_is_saved` |
| Preferences open, and a crash cannot write passwords to the disk | `preferences_and_core_limit` |
| A session for this computer is added once, and stays deleted | `a_session_for_this_computer_is_added_once` |
| Folders can be nested and moved | `folders_can_be_nested_and_moved` |
| Folders disappear when their last session is gone | `empty_folders_are_removed` |

#### Incus containers: 12 passed

These tests use a stand-in for Incus, so that they never touch real containers.

| What was tested | Name |
|---|---|
| Containers on this computer are listed and opened | `incus_here` |
| Containers on a server | `incus_on_a_server` |
| A connection is checked before it is saved | `incus_is_checked_before_saving` |
| Containers can be started, stopped and deleted | `incus_containers_can_be_changed` |
| The same on a server | `incus_containers_change_on_a_server` |
| Several containers are changed together | `incus_several_containers_can_be_changed` |
| Several containers are deleted together | `incus_several_containers_can_be_deleted` |
| Closing the window cancels what has not started yet | `incus_closing_the_window_cancels_the_rest` |
| Containers can be arranged in groups | `incus_containers_can_be_grouped` |
| Whole groups can be started and stopped | `incus_groups_can_be_started_and_stopped` |
| Groups without containers are removed | `incus_groups_without_containers_are_removed` |
| Problems are explained | `incus_problems_are_shown` |

### Single functions of the code

| Area | Passed | Examples |
|---|---|---|
| Saved sessions and folders | 9 | Refuses values that `ssh` could misunderstand |
| File transfers | 9 | A cancelled download keeps the existing file |
| Interface | 13 | No key has two meanings, numbering of tabs, order in the split view |
| Settings | 6 | Never overwrites a file that it cannot read |
| `ssh` commands | 5 | Every setting is passed on correctly |
| Password file and key | 4 | A wrong key or any change to the file is noticed |
| Password prompts, Incus list, terminal colours | 3 | Text is readable in the light and the dark theme |
| `app.properties` | 5 | Wrong or missing values are refused |
| **Total** | **54** | |

### The finished archives on each Linux system

Each archive is unpacked in a container with only the packages that the app asks for. The app is
started and used there: commands in a terminal, saving a password in the keyring, and
logging in over SSH with it.

| System | Archive | Result | Time |
|---|---|---|---|
| Rocky Linux 10.3 | `rocky10` | Passed | 16 s |
| AlmaLinux 10.3 | `rocky10` | Passed | 20 s |
| Fedora 42 | `fedora` | Passed | 20 s |
| Fedora 45 | `fedora` | Passed | 24 s |
| Debian 13 | `debian13` | Passed | 14 s |
| Ubuntu 25.10 | `ubuntu` | Passed | 17 s |
| Ubuntu 26.04 | `ubuntu` | Passed | 20 s |
| Arch Linux | `arch` | Passed | 17 s |
| openSUSE Tumbleweed | `opensuse` | Passed | 16 s |

The times are for the whole test, including starting the container. They say nothing about
the speed of the app on that system.

### Messages on systems that cannot run the app

If the app cannot start, it has to say why. All 19 cases gave the right answer:

| Case | Passed |
|---|---|
| Libraries are missing: names the right command for the system | 6 |
| The system is too old: Fedora 40, Debian 12, Ubuntu 24.04, Linux Mint 22.1, openSUSE Leap 15.6 | 5 |
| An unknown Linux system | 1 |
| ARM processor, or an Intel or AMD processor that is too old | 2 |
| Files of the archive are missing | 1 |
| No graphical desktop | 3 |
| Starts normally, also through a link | 1 |

## 5. What these results do not show

- **Other computers.** All numbers are from one fast desktop computer. Slower ones take longer.
- **A real screen.** The tests used a hidden desktop, without a graphics card or monitor.
- **A real network.** The SSH server was on the same computer.
- **Days of use.** The longest measurement took less than a minute.
- **Other terminal apps.** Nothing was compared with them.

## 6. Run it yourself

Set up the computer first; see [mXterm-development.md](mXterm-development.md).

| Command | What it does | Time |
|---|---|---|
| `scripts/build_app.sh bench` | Measures start, memory, leaks, output and idle use | About 1 minute |
| `scripts/build_app.sh test` | Runs the 54 tests of single functions and the 71 of the app | About 1.5 minutes |
| `scripts/build_app.sh check` | Formatting, code quality, vulnerabilities, licences | A few seconds |
| `scripts/build_app.sh` | The full build with all 153 tests; replaces the files in `dist/` | 15 minutes the first time |

The times are for a computer like the one above. When the code has to be compiled first, it takes a
few minutes longer.

A single test of the app, with its measurements:

```bash
cargo build --locked --profile bench-ui --features dev-hooks
VERBOSE=1 scripts/ui-test.sh target/bench-ui/mXterm file_panel
```

For reliable numbers, close other programs, and run each measurement at least three times.
