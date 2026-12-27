#!/usr/bin/env bash
# Runs a command on a hidden display with its own D-Bus session, settings and
# runtime folder, so tests never touch your desktop, keyring or saved sessions.
# An empty folder stands in for ~/.ssh, because `ssh` ignores $HOME.
#   scripts/headless.sh COMMAND [ARGUMENT...]
set -euo pipefail

if [[ ${1:-} == --hide-ssh ]]; then
    ssh=$2 uid=$3 gid=$4
    shift 4
    mount --bind "$ssh" "$HOME/.ssh"
    # In here root's files belong to nobody, which `ssh` rejects, so it gets
    # copies. Its includes of other system files have the same problem.
    cp -rL /etc/ssh/ssh_config /etc/ssh/ssh_config.d "$ssh/../etc-ssh/"
    sed -i '\#^[[:space:]]*Include /etc/crypto-policies#d' "$ssh"/../etc-ssh/ssh_config.d/*.conf
    mount --bind "$ssh/../etc-ssh" /etc/ssh
    exec unshare --user --map-user="$uid" --map-group="$gid" \
        dbus-run-session -- "$0" --inside "$@"
elif [[ ${1:-} != --inside ]]; then
    root=$(mktemp -d "${XDG_RUNTIME_DIR:?}/mXterm-test.XXXXXX")
    trap 'rm -rf "$root"' EXIT
    mkdir -m 700 "$root/run" "$root/config" "$root/data" "$root/cache" "$root/ssh" "$root/etc-ssh"
    mkdir -p -m 700 "$HOME/.ssh"
    env -u DISPLAY -u WAYLAND_DISPLAY -u SSH_AUTH_SOCK \
        XDG_RUNTIME_DIR="$root/run" XDG_CONFIG_HOME="$root/config" \
        XDG_DATA_HOME="$root/data" XDG_CACHE_HOME="$root/cache" \
        GIO_USE_VFS=local GSETTINGS_BACKEND=memory \
        unshare --map-root-user --mount "$0" --hide-ssh "$root/ssh" "$(id -u)" "$(id -g)" "$@" 2> >(grep -v '^dbus-daemon\[' >&2)
    exit
fi

shift
mutter --headless --wayland --virtual-monitor 1280x800 \
    --wayland-display mXterm-test >"$XDG_RUNTIME_DIR/mutter.log" 2>&1 &
compositor=$!
trap 'kill $compositor 2>/dev/null || true; wait $compositor 2>/dev/null || true' EXIT
for _ in {1..100}; do
    [[ -S $XDG_RUNTIME_DIR/mXterm-test ]] && break
    sleep 0.05
done
[[ -S $XDG_RUNTIME_DIR/mXterm-test ]] || { cat "$XDG_RUNTIME_DIR/mutter.log" >&2; exit 1; }
# An unlocked, empty keyring for saved passwords.
printf 'test' | gnome-keyring-daemon --unlock --components=secrets >/dev/null 2>&1
# The compositor's own X server, for X11 forwarding.
DISPLAY=$(sed -n "s/.*Using public X11 display \(:[0-9]*\).*/\1/p" "$XDG_RUNTIME_DIR/mutter.log")
XAUTHORITY=$(compgen -G "$XDG_RUNTIME_DIR/.mutter-Xwaylandauth.*" || true)
export DISPLAY XAUTHORITY
WAYLAND_DISPLAY=mXterm-test GDK_BACKEND=wayland "$@"
