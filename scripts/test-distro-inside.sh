#!/usr/bin/env bash
# Runs in a container of test-distros.sh, as its root. Tests the app in /app:
#   1. from outside, by keyboard: a command in a local shell, and one over SSH
#   2. /hooks, the same code with a script driver: saving a password in the keyring
#      and logging in with it
set -euo pipefail
fail() { echo "$*"; [[ ! -s /root/log ]] || tail -n 30 /root/log; exit 1; }

password='S3cret pass"x'
export HOME=/root XDG_RUNTIME_DIR=/run/x XDG_CONFIG_HOME=/root/.config SHELL=/bin/bash

# until_file FILE TEXT: waits for what a command in the app writes.
until_file() {
    for _ in {1..100}; do
        [[ $(cat "$1" 2>/dev/null) != *"$2"* ]] || return 0
        sleep 0.1
    done
    fail "$1 was not written by the app, or has: $(cat "$1" 2>&1)"
}

outside_x() {
    export DISPLAY=:7 GDK_BACKEND=x11
    Xvfb :7 -screen 0 1100x700x24 >/dev/null 2>&1 &
    until xdotool getmouselocation >/dev/null 2>&1; do sleep 0.1; done
    openbox >/dev/null 2>&1 &
    # Only a running window manager answers this.
    for _ in {1..50}; do xdotool get_num_desktops >/dev/null 2>&1 && break; sleep 0.1; done
    "/app/$NAME" >/root/log 2>&1 &
    local app=$! window=
    # The "--sync" of older versions of xdotool may wait forever.
    for _ in {1..100}; do
        window=$(xdotool search --onlyvisible --name "^$TITLE" 2>/dev/null | head -n 1) || true
        [[ -z $window ]] || break
        sleep 0.2
    done
    [[ -n $window ]] ||
        fail "no window, only: $(for id in $(xdotool search --name .); do xdotool getwindowname "$id"; done)"
    sleep 1
    xdotool windowmove "$window" 0 0 windowsize "$window" 1100 700 windowactivate "$window"
    sleep 1
    xdotool type --delay 30 'echo local-$((40+2)) >/tmp/local'
    xdotool key Return
    until_file /tmp/local local-42
    # The search box is at the top of the side panel; Enter opens the first match.
    xdotool mousemove 140 60 click 1
    sleep 0.5
    xdotool type --delay 30 'key login'
    sleep 0.7
    xdotool key Return
    sleep 3
    xdotool type --delay 30 'echo $USER-$SSH_CONNECTION >/tmp/remote'
    xdotool key Return
    until_file /tmp/remote "tester-127.0.0.1"
    import -window root "/shots/$TEST.png" 2>/dev/null || magick import -window root "/shots/$TEST.png"
    kill "$app"
    wait "$app" || true
}

outside_mutter() {
    export WAYLAND_DISPLAY=mXterm-test GDK_BACKEND=wayland
    mutter --headless --wayland --no-x11 --virtual-monitor 1280x800 --wayland-display mXterm-test >/root/mutter.log 2>&1 &
    for _ in {1..100}; do [[ ! -S $XDG_RUNTIME_DIR/mXterm-test ]] || break; sleep 0.1; done
    "/app/$NAME" >/root/log 2>&1 &
    local app=$!
    sleep 3
    # "id >l" and Enter, by key code.
    /scripts/fake-input.py key:23 key:32 key:57 shift:key:52 key:38 key:28
    until_file /root/l uid=0
    kill $app
    wait $app || true
}

inside() {
    # Every desktop has this folder; without it, newer versions create no keyring.
    mkdir -p -m 700 /root/.local /root/.local/share
    printf 'test' | gnome-keyring-daemon --unlock --components=secrets >/dev/null 2>&1
    printf '%s\n' "wait 1000" "save-password lab $password" "action win.open-session lab" 'until $' \
        'type echo logged-in-$((40+2))\n' "until logged-in-42" \
        "action win.open-session key" 'until $' "action win.toggle-files" "until-listed .ssh" \
        "action win.split-view" "wait 700" "shot /shots/$TEST-split.png" \
        "action win.about" "wait 500" "shot-popup /shots/$TEST-about.png" quit >/root/script
    MXTERM_SCRIPT=/root/script timeout 60 /hooks >/root/output 2>/root/log ||
        fail "$(</root/output) $(tail -n 5 /root/sshd.log)"
    grep -q 'password saved' /root/output || fail "$(</root/output)"
    grep -q 'Accepted password' /root/sshd.log || fail "the saved password was not used"
}

if [[ ${1:-} == --session ]]; then
    if command -v Xvfb >/dev/null; then outside_x; else outside_mutter; fi
    # The first one may still be ending, and there can only be one.
    for _ in {1..50}; do pgrep -x "$NAME.bin" >/dev/null || break; sleep 0.1; done
    ! grep -iE 'panicked|critical|could not be drawn' /root/log | grep -v 'a11y' || fail "the app complained"
    inside
    ! grep -iE 'panicked|critical|could not be drawn' /root/log | grep -v 'a11y' || fail "the app complained"
    . /etc/os-release
    echo "$(</root/version) on $PRETTY_NAME"
    exit
fi

"/app/$NAME" --version >/root/version
if command -v qemu-x86_64 >/dev/null; then
    # The first 64-bit processors, without any later feature.
    qemu-x86_64 -cpu qemu64 "/app/$NAME.bin" --version >/root/old 2>&1 && cmp /root/version /root/old ||
        fail "it does not run on an old processor: $(</root/old)"
fi

# An SSH server with its own user.
useradd -m -s /bin/bash tester
echo "tester:$password" | chpasswd
ssh-keygen -A >/dev/null
mkdir -p /run/sshd /root/.ssh
chmod 700 /root/.ssh
ssh-keygen -qt ed25519 -N '' -f /root/.ssh/test_key
# The prompts of the systems differ, and the test waits for this one.
echo "PS1='$ '" >/home/tester/.bash_profile
install -d -m 700 -o tester -g "$(id -g tester)" /home/tester/.ssh
install -m 600 -o tester -g "$(id -g tester)" /root/.ssh/test_key.pub /home/tester/.ssh/authorized_keys
"$(command -v sshd || echo /usr/sbin/sshd)" -p 2222 -o PasswordAuthentication=yes -o UsePAM=no \
    -o PermitUserEnvironment=no -E /root/sshd.log
for _ in {1..50}; do
    ssh-keyscan -p 2222 127.0.0.1 >/root/.ssh/known_hosts 2>/dev/null && [[ -s /root/.ssh/known_hosts ]] && break
    sleep 0.1
done

mkdir -p -m 700 "$XDG_RUNTIME_DIR" "$XDG_CONFIG_HOME/$APP_ID"
cat >"$XDG_CONFIG_HOME/$APP_ID/config.toml" <<END
version = 3
[settings]
show_about_at_start = false
local_session_added = true
[[sessions]]
id = "key"
name = "Key login"
host = "127.0.0.1"
port = 2222
user = "tester"
key_file = "/root/.ssh/test_key"
[[sessions]]
id = "lab"
name = "Password login"
host = "127.0.0.1"
port = 2222
user = "tester"
END

# What other services say is only of interest if something fails.
if ! dbus-run-session -- bash /scripts/test-distro-inside.sh --session 2>/root/session.log; then
    grep -v 'portal\|dbus-daemon' /root/session.log | tail -n 10
    exit 1
fi
