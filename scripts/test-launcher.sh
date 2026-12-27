#!/usr/bin/env bash
# Checks what the start script in the archive says on systems that cannot run the
# app. Uses bare containers without GTK or network, which are made to look like
# other systems.
#   scripts/test-launcher.sh ARCHIVE     the one for Rocky Linux, which checks most
set -euo pipefail
archive=$(realpath "$1")
cd "$(dirname "$(readlink -f "$0")")/.."
. scripts/systems.sh
name=$(property APP_COMPILE_NAME)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/app dir" "$tmp/results"
tar -xzf "$archive" -C "$tmp/app dir"
cp -r "$tmp/app dir" "$tmp/incomplete"
rm "$tmp/incomplete/$name.bin"

# check TITLE WANTED [PODMAN OPTIONS]: the script must fail and say WANTED.
check() {
    local title=$1 want=$2 said code=0
    shift 2
    said=$(podman run --rm --network none --env "DISPLAY=${SCREEN-:0}" --security-opt label=disable \
        --volume "$tmp:/t:ro" "$@" quay.io/rockylinux/rockylinux:10 \
        "/t/${FOLDER:-app dir}/$name" 2>&1) || code=$?
    if [[ $code == 1 && $said == *"$want"* ]]; then
        echo "ok      $title"
    else
        touch "$tmp/results/failed"
        printf 'FAILED  %s, exit code %s, expected: %s\n%s\n' "$title" "$code" "$want" "$said"
    fi
    [[ -z ${SHOW:-} ]] || printf '%s\n\n' "$said"
}

# system ID VERSION [ID_LIKE]: prints the option that imitates a distribution.
system() {
    printf 'ID="%s"\nVERSION_ID="%s"\nID_LIKE="%s"\nPRETTY_NAME="%s %s"\n' \
        "$1" "$2" "${3:-}" "$1" "$2" >"$tmp/os-$1-$2"
    echo "--volume=$tmp/os-$1-$2:/etc/os-release:ro"
}

mkdir "$tmp/arm"
printf '#!/bin/sh\necho aarch64\n' >"$tmp/arm/uname"
chmod +x "$tmp/arm/uname"
sed 's/ avx2 / /' /proc/cpuinfo >"$tmp/cpuinfo"

{
    check "Rocky 10" "sudo dnf install $DNF_PACKAGES" &
    check "Fedora 43" "sudo dnf install" "$(system fedora 43)" &
    check "Fedora 40" "too old" "$(system fedora 40)" &
    check "Debian 13" "sudo apt install $APT_PACKAGES" "$(system debian 13)" &
    wait
    check "Debian 12" "too old" "$(system debian 12)" &
    check "Ubuntu 26.04" "sudo apt install" "$(system ubuntu 26.04 debian)" &
    check "Ubuntu 24.04" "too old" "$(system ubuntu 24.04 debian)" &
    check "Mint 22.1" "too old" "$(system linuxmint 22.1 "ubuntu debian")" &
    wait
    check "Tumbleweed" "sudo zypper install $ZYPPER_PACKAGES" \
        "$(system opensuse-tumbleweed 20261220 "opensuse suse")" &
    check "Leap 15.6" "too old" "$(system opensuse-leap 15.6 "suse opensuse")" &
    check "Arch" "sudo pacman -Syu --needed $PACMAN_PACKAGES" "$(system arch "")" &
    check "unknown system" "with the package" "$(system other 1)" &
    wait
    check "ARM" "another kind (aarch64)" --env PATH=/t/arm:/usr/bin &
    check "old processor" 'lacks "avx2"' --volume "$tmp/cpuinfo:/proc/cpuinfo:ro" &
    FOLDER=incomplete check "incomplete archive" "Keep all files" &
    SCREEN="" check "server without a desktop" "needs a graphical desktop" &
    wait
}

# Here the app can run: arguments and links must work, and the app itself must say it
# too when it is started without the script.
app="$tmp/app dir/$name"
if [[ $("$app" --version) == "$("$app.bin" --version)" ]] &&
    ln -s "$app" "$tmp/link" && "$tmp/link" --version >/dev/null; then
    echo "ok      starts here, also through a link"
else
    echo "FAILED  to start here"
    touch "$tmp/results/failed"
fi
for start in "$tmp/link" "$app.bin"; do
    said=$(env -u DISPLAY -u WAYLAND_DISPLAY XDG_RUNTIME_DIR="$tmp" "$start" 2>&1) && code=0 || code=$?
    if [[ $code == 1 && $said == *"needs a graphical desktop"* ]]; then
        echo "ok      no desktop, $(basename "$start")"
    else
        echo "FAILED  no desktop, $(basename "$start"): $said"
        touch "$tmp/results/failed"
    fi
done
[[ ! -e $tmp/results/failed ]]
