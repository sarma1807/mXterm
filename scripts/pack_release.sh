#!/usr/bin/env bash
# Packs one archive for each system in scripts/systems.sh, with a checksum, and
# README.txt next to them. The builds must exist; see scripts/build_app.sh.
#   scripts/pack_release.sh FOLDER
set -euo pipefail
folder=$(realpath -m "$1")
cd "$(dirname "$(readlink -f "$0")")/.."
. scripts/systems.sh
fail() { echo "error: $*" >&2; exit 1; }

name=$(property APP_COMPILE_NAME)
title=$(property APP_DISPLAY_NAME)
wanted="$title $(property APP_VERSION) ($(property APP_VERSION_DATE))"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$folder"
scripts/third_party_licenses.py >"$work/THIRD-PARTY-LICENSES.txt"

for line in "${SYSTEMS[@]}"; do
    read -r system build _ <<<"$line"
    case $build in
        native) app=target/release/mXterm flags=$NATIVE_CPU_FLAGS ;;
        portable) app=target/portable/release/mXterm flags= ;;
        *) fail "unknown build $build" ;;
    esac
    # Never pack another app, an old version, or a test build.
    [[ $("$app" --version) == "$wanted" ]] || fail "$app is \"$("$app" --version)\", not $wanted"
    ! grep -qa "$HOME" "$app" || fail "$app contains the path of your home folder"
    ! grep -qa MXTERM_SCRIPT "$app" || fail "$app is a test build"
    files=$work/$system
    mkdir "$files"
    install -m 755 "$app" "$files/$name.bin"
    sed -e "s/@DISPLAY_NAME@/$title/g" -e "s/@CPU_FLAGS@/$flags/" \
        -e "s/@DNF_PACKAGES@/$DNF_PACKAGES/" -e "s/@APT_PACKAGES@/$APT_PACKAGES/" \
        -e "s/@ZYPPER_PACKAGES@/$ZYPPER_PACKAGES/" -e "s/@PACMAN_PACKAGES@/$PACMAN_PACKAGES/" \
        scripts/launcher.sh >"$files/$name"
    ! grep -n '@[A-Z_]*@' "$files/$name" || fail "a placeholder was not replaced"
    chmod 755 "$files/$name"
    install -m 644 "$README_TEXT" "$files/README.txt"
    install -m 644 "$work/THIRD-PARTY-LICENSES.txt" "$files/"
    archive=$(archive_name "$system")
    # Fixed order, owner and time: the same program gives the same archive.
    tar --sort=name --owner=0 --group=0 --numeric-owner \
        --mtime="$(property APP_VERSION_DATE) 00:00Z" -C "$files" \
        -cf - "$name" "$name.bin" README.txt THIRD-PARTY-LICENSES.txt | gzip -n9 >"$folder/$archive"
    (cd "$folder" && sha256sum "$archive" >"$archive.sha256")
    echo "Packed $archive"
done
install -m 644 "$README_TEXT" "$folder/README.txt"
