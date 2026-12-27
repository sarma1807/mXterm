#!/usr/bin/env bash
# Uses the app from the archive of each system on that system: in a container with
# only the packages that the start script says to install, and what the test needs.
#   scripts/test-distros.sh FOLDER [SYSTEMS]
# FOLDER has the archives. SYSTEMS are names from the last column in
# scripts/systems.sh, such as fedora42; without them all are tested. Pictures of the
# app are left in target/shots-distros/. What is tested is in test-distro-inside.sh.
set -euo pipefail
folder=$(realpath "$1")
shift
cd "$(dirname "$(readlink -f "$0")")/.."
. scripts/systems.sh
name=$(property APP_COMPILE_NAME)
shots=$PWD/target/shots-distros
mkdir -p "$shots"

# What the test itself needs is installed first, the packages of the app last. Bare
# containers have no fonts, which every desktop has.
# prepare TEST: sets the image, the tools and the command that the user is told.
prepare() {
    local x="xdotool openbox"
    case $1 in
        rocky10 | alma10)
            base=quay.io/rockylinux/rockylinux:10
            [[ $1 == rocky10 ]] || base=docker.io/library/almalinux:10
            # They have neither Xvfb nor xdotool, so Mutter is used like in ui-test.sh.
            tools="dnf install -y mutter python3-gobject-base openssh-server gnome-keyring dbus-daemon dejavu-sans-mono-fonts procps-ng"
            install="dnf install $DNF_PACKAGES" yes="dnf install -y $DNF_PACKAGES"
            ;;
        fedora*)
            base=registry.fedoraproject.org/fedora:${1#fedora}
            tools="dnf install -y $x xorg-x11-server-Xvfb ImageMagick openssh-server gnome-keyring dbus-daemon dejavu-sans-mono-fonts procps-ng"
            install="dnf install $DNF_PACKAGES" yes="dnf install -y $DNF_PACKAGES"
            ;;
        debian* | ubuntu*)
            base=docker.io/library/${1%%[0-9]*}:${1#"${1%%[0-9]*}"}
            tools="apt-get update && apt-get install -y $x xvfb imagemagick openssh-server gnome-keyring dbus fonts-dejavu-core procps"
            # To imitate an old processor.
            [[ $1 != debian* ]] || tools+=" qemu-user"
            install="apt install $APT_PACKAGES" yes="apt-get install -y $APT_PACKAGES"
            ;;
        tumbleweed)
            base=registry.opensuse.org/opensuse/tumbleweed:latest
            tools="zypper --non-interactive install --allow-downgrade --force-resolution $x xorg-x11-server-Xvfb ImageMagick openssh-server gnome-keyring dbus-1-daemon dejavu-fonts procps shadow gawk"
            install="zypper install $ZYPPER_PACKAGES" yes="zypper --non-interactive install $ZYPPER_PACKAGES"
            ;;
        arch)
            base=docker.io/library/archlinux:latest
            tools="pacman -Syu --noconfirm --needed $x xorg-server-xvfb imagemagick openssh gnome-keyring dbus ttf-dejavu procps-ng"
            install="pacman -Syu --needed $PACMAN_PACKAGES" yes="pacman -Syu --noconfirm --needed $PACMAN_PACKAGES"
            ;;
        *) echo "unknown system: $1"; return 1 ;;
    esac
}

try() {
    local test=$1 system=$2 build=$3 base tools install yes image said hooks
    prepare "$test"
    image=localhost/$name-distro-$test
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    mkdir "$tmp/app"
    tar -xzf "$folder/$(archive_name "$system")" -C "$tmp/app"

    # On the bare system, the start script must name the packages used below.
    said=$(podman run --rm --network none --security-opt label=disable --env DISPLAY=:0 \
        --volume "$tmp/app:/app:ro" "$base" "/app/$name" 2>&1) && return 1
    if [[ $said != *"sudo $install"* ]]; then
        printf 'The start script does not say: sudo %s\n%s\n' "$install" "$said"
        return 1
    fi
    printf 'FROM %s\nENV DEBIAN_FRONTEND=noninteractive\nRUN %s\nRUN %s\n' \
        "$base" "$tools" "$yes" >"$tmp/Containerfile"
    podman build --tag "$image" - <"$tmp/Containerfile" >"$logs/$test.image" 2>&1 ||
        { tail -n 20 "$logs/$test.image"; return 1; }
    # The keyring needs IPC_LOCK, which every desktop has.
    # The same code with the script driver, for what cannot be done from outside.
    hooks=target/bench-ui/mXterm
    [[ $build == native ]] || hooks=target/portable/bench-ui/mXterm
    podman run --rm --network none --security-opt label=disable --shm-size 512m \
        --cap-add IPC_LOCK \
        --env NAME="$name" --env TITLE="$(property APP_DISPLAY_NAME)" --env LANG=C.UTF-8 \
        --env APP_ID="$(property APP_ID)" --env TEST="$test" \
        --volume "$tmp/app:/app:ro" --volume "$PWD/$hooks:/hooks:ro" \
        --volume "$PWD/scripts:/scripts:ro" --volume "$shots:/shots" \
        "$image" timeout 120 bash /scripts/test-distro-inside.sh
}

# run TEST SYSTEM BUILD: reports at once, since the first time takes minutes.
run() {
    local start=$SECONDS
    # Not in an "if" or before "&&", where "set -e" would have no effect.
    (set -e; try "$@") >"$logs/$1" 2>&1 &
    if wait $!; then
        touch "$logs/$1.passed"
        echo "ok      $1, $((SECONDS - start)) s: $(tail -n 1 "$logs/$1")"
    else
        echo "FAILED  $1, $((SECONDS - start)) s"$'\n'"$(sed 's/^/        /' "$logs/$1")"
    fi
}

wanted=" $* "
logs=$(mktemp -d)
# In a full build, all details go into its log; the terminal only shows a line for each system.
finish() {
    local file
    if [[ -n ${BUILD_APP_LOG:-} ]]; then
        for file in "$logs"/*; do
            [[ ! -s $file ]] || { printf '\n-- Details: %s --\n' "${file##*/}"; cat "$file"; }
        done >>"$BUILD_APP_LOG"
    fi
    rm -rf "$logs"
}
trap finish EXIT
tests=()
for line in "${SYSTEMS[@]}"; do
    read -r system build _ names <<<"$line"
    for test in $names; do
        [[ $# == 0 || $wanted == *" $test "* ]] || continue
        # Four at a time, so that waiting times in the tests stay reliable.
        while (($(jobs -rp | wc -l) >= 4)); do wait -n || true; done
        run "$test" "$system" "$build" &
        tests+=("$test")
    done
done
((${#tests[@]} > 0)) || { echo "No such system: $*"; exit 1; }
wait || true
for test in "${tests[@]}"; do
    [[ -e $logs/$test.passed ]] || exit 1
done
