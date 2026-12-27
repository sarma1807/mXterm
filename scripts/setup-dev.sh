#!/usr/bin/env bash
# Prepares a computer with Rocky Linux 10 for developing this app. Run it once, as your
# normal user, before anything else. docs/mXterm-development.md explains the rest.
#
#   scripts/setup-dev.sh          install what is missing, then check everything
#   scripts/setup-dev.sh --check  only check, change nothing
#   scripts/setup-dev.sh --help   show this text
#
# What it changes:
#   - installs system packages with dnf; sudo asks for your password
#   - enables CRB, an official package source of Rocky Linux that is off by default
#   - installs cargo-audit into ~/.cargo, for your user only
# It is safe to run again: what is already there is left alone.
#
# It needs an x86-64-v3 processor (Intel since about 2013, AMD since about 2015), an
# internet connection, and a user who may use sudo.
set -euo pipefail

# Every system package the project needs is listed here and nowhere else.
PACKAGES=(
    # Compiler and build tools
    rust cargo clippy rustfmt gcc pkgconf-pkg-config
    # Interface, terminal and keyring libraries
    gtk4-devel libadwaita-devel vte291-gtk4-devel libsecret-devel
    # Needed when the app runs; the font is its default one
    openssh-clients gnome-keyring redhat-mono-vf-fonts
    # Tests and benchmark: a throwaway SSH server and a hidden display
    openssh-server openssl mutter xorg-x11-server-Xwayland dbus-daemon
    python3 python3-gobject-base curl libsecret xorg-x11-xauth xprop procps-ng diffutils
    # Two tests of the file panel wait for the folder ~/.cache on the test server. It is
    # made at login by flatpak, and only if gvfs is there too.
    flatpak gvfs-client
    # The archives for other systems, and testing them there
    podman
    # Packaging
    tar gzip desktop-file-utils
)
MODULES=(gtk4 libadwaita-1 vte-2.91-gtk4 libsecret-1)
MIN_RUST=1.92
CARGO_AUDIT_VERSION=0.23.0

fail() { echo "error: $*" >&2; exit 1; }
step() { printf '\n== %s ==\n' "$*"; }

check_only=false
[[ $# -le 1 ]] || fail "expected at most one option (try --help)"
case "${1:-}" in
    "") ;;
    --check) check_only=true ;;
    -h | --help) sed -n '2,/^set/s/^# \{0,1\}//p' "$0"; exit 0 ;;
    *) fail "unknown option $1 (try --help)" ;;
esac

# What no package can change comes first.
[[ $EUID -ne 0 ]] || fail "run this as your normal user, without sudo; it calls sudo itself"
# shellcheck source=/dev/null
. /etc/os-release
[[ $ID == rocky && ${VERSION_ID%%.*} == 10 ]] ||
    fail "development needs Rocky Linux 10 (this is ${PRETTY_NAME:-unknown}). A virtual machine will do."
[[ $(uname -m) == x86_64 ]] || fail "development needs a 64-bit Intel or AMD processor (this is $(uname -m))"
[[ $(/lib64/ld-linux-x86-64.so.2 --help) == *'x86-64-v3 (supported'* ]] ||
    fail "the processor is too old, or the virtual machine hides its features; then set its processor type to \"host\""

audit_bin="${CARGO_HOME:-$HOME/.cargo}/bin/cargo-audit"
have_audit() {
    [[ -x $audit_bin && "$("$audit_bin" --version 2>/dev/null)" == *" $CARGO_AUDIT_VERSION" ]]
}

missing_packages() {
    local package
    for package in "${PACKAGES[@]}"; do
        rpm -q --whatprovides "$package" >/dev/null 2>&1 || echo "$package"
    done
}

# Prints what is wrong and how to put it right. Prints nothing if all is well.
problems() {
    local packages rust_version module
    mapfile -t packages < <(missing_packages)
    if ((${#packages[@]})); then
        echo "System packages are missing: ${packages[*]}"
        echo "    Run: scripts/setup-dev.sh"
    fi
    if ! have_audit; then
        echo "cargo-audit $CARGO_AUDIT_VERSION is missing."
        echo "    Run: scripts/setup-dev.sh"
    fi
    if command -v rustc >/dev/null; then
        rust_version=$(rustc --version | cut -d' ' -f2)
        if [[ $(printf '%s\n' "$MIN_RUST" "$rust_version" | sort -V | head -n1) != "$MIN_RUST" ]]; then
            echo "Rust $MIN_RUST or newer is needed, but $(command -v rustc) is $rust_version."
            echo "    Run: sudo dnf upgrade rust cargo clippy rustfmt"
            echo "    If the path is in ~/.cargo, it is from rustup; then run: rustup update"
        fi
    fi
    if command -v pkg-config >/dev/null; then
        for module in "${MODULES[@]}"; do
            pkg-config --exists "$module" || echo "The headers for $module were not found."
        done
    fi
    # The test SSH server and podman give users other than you to their processes.
    if ! unshare --map-auto --map-root-user true 2>/dev/null; then
        echo "Your user cannot create user namespaces, which the tests and podman need."
        echo "    If /etc/subuid and /etc/subgid have no line for $(id -un), run this, then log in again:"
        echo "    sudo usermod --add-subuids 100000-165535 --add-subgids 100000-165535 $(id -un)"
        echo "    With other users in these files, choose numbers that are not in use there."
    fi
    if [[ ! -d ${XDG_RUNTIME_DIR:-} || ! -w ${XDG_RUNTIME_DIR:-} ]]; then
        echo "XDG_RUNTIME_DIR is not set, or is not your folder. The tests need it."
        echo "    Log in directly, on the desktop or with ssh, instead of using su or sudo."
    fi
}

if ! $check_only; then
    step "System packages"
    mapfile -t missing < <(missing_packages)
    if ((${#missing[@]})); then
        command -v sudo >/dev/null || fail "sudo is not installed; as root, run: dnf install sudo"
        echo "To install: ${missing[*]}"
        # libadwaita-devel and vte291-gtk4-devel are in CRB, which is off on a fresh system.
        if [[ $'\n'$(dnf -q repolist --enabled) != *$'\ncrb '* ]]; then
            rpm -q dnf-plugins-core >/dev/null || sudo dnf install -y dnf-plugins-core
            sudo dnf config-manager --set-enabled crb
        fi
        sudo dnf install -y "${missing[@]}"
    else
        echo "All are installed."
    fi

    step "cargo-audit $CARGO_AUDIT_VERSION, which looks for known vulnerabilities"
    if have_audit; then
        echo "It is installed."
    else
        echo "Compiling it takes a few minutes. A warning about PATH at the end can be ignored."
        cargo install cargo-audit --version "$CARGO_AUDIT_VERSION" --locked
    fi
    step "Checking"
fi

found=$(problems)
if [[ -n $found ]]; then
    printf '%s\n\nThis computer is not ready yet; see above.\n' "$found"
    exit 1
fi
echo "Everything is installed: Rust $(rustc --version | cut -d' ' -f2), GTK $(pkg-config --modversion gtk4)."
$check_only || cat <<'END'

This computer is ready. Next:
  scripts/build_app.sh run     build the app and start it
  scripts/build_app.sh test    run all tests
  scripts/build_app.sh help    show everything else
Read docs/mXterm-development.md for how to work on the app.
END
