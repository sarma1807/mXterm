#!/usr/bin/env bash
# Frees disk space after a build. docs/mXterm-cleanup.md explains it in detail.
#
#   scripts/cleanup_unwanted.sh --dry-run  show what would be deleted, delete nothing
#   scripts/cleanup_unwanted.sh            show the same and delete it at once, without asking
#   scripts/cleanup_unwanted.sh --help     show this text
#
# Deleted:
#   - target/: compiled files, and the pictures that the tests took. The next build makes
#     them again, but takes longer.
#   - in dist/: everything that is not from the current version in app.properties, such as
#     archives of older versions. Copy those elsewhere first if you want to keep them.
#   - backup files of editors and patch tools in the project: *~ *.swp *.orig *.rej *.rs.bk
#   - temporary folders of tests that were interrupted
#   - container images made by the full build
#
# Never touched: the finished app and its archives in dist/, the source code, and your
# settings and saved passwords. Container images that were downloaded stay as well, as other
# programs may use them; they are listed, with the command that deletes them.
#
# It needs a finished build of the current version in dist/, and stops before deleting
# anything if there is none, or if a build or test is running. Run it as your normal user,
# without sudo.
set -euo pipefail
self=$(readlink -f "$0")
cd "$(dirname "$self")/.."

fail() { echo "error: $*" >&2; exit 1; }
# Before anything is deleted.
stop() { fail "$*"$'\n'"Nothing was deleted."; }

mode=delete
[[ $# -le 1 ]] || fail "expected at most one option (try --help)"
case "${1:-}" in
    "") ;;
    --dry-run) mode=list ;;
    -h | --help) sed -n '2,/^set/s/^# \{0,1\}//p' "$self"; exit ;;
    *) fail "unknown option $1 (try --help)" ;;
esac

[[ $EUID -ne 0 ]] || stop "run this as your normal user, without sudo"
[[ -f app.properties && -f Cargo.toml ]] || stop "$PWD is not the project folder"
# property and SYSTEMS.
. scripts/systems.sh

# The same lock as in build_app.sh, so that no build can start meanwhile.
if [[ -z ${CLEANUP_LOCKED:-} ]]; then
    status=0
    CLEANUP_LOCKED=1 flock -n -o -E 75 app.properties "$self" "$@" || status=$?
    ((status != 75)) || stop "a build is still running; try again when it has finished"
    exit "$status"
fi

name=$(property APP_COMPILE_NAME)
version=$(property APP_VERSION)
display_name=$(property APP_DISPLAY_NAME)
[[ -n $name && -n $version ]] || stop "app.properties has no name or version"
archive=$name-$version-$(uname -m).tar.gz

# Builds and tests that were started without build_app.sh. Only processes working in this
# folder count, not builds of other projects.
for pid in $(pgrep -u "$EUID" -x cargo) \
    $(pgrep -u "$EUID" -f '^bash .*(build_app|ui-test|headless|bench|test-sshd)\.sh'); do
    folder=$(readlink "/proc/$pid/cwd") || continue
    [[ $folder != "$PWD" && $folder != "$PWD"/* ]] ||
        stop "a build or test is still running (process $pid); try again when it has finished"
done

# Nothing is deleted unless the final build is there and works.
build_first="build it first with scripts/build_app.sh, or scripts/build_app.sh quick"
[[ -x dist/$name ]] || stop "dist/$name does not exist; $build_first"
built=$("dist/$name" --version) || stop "dist/$name does not start; $build_first"
[[ $built == "$display_name $version "* ]] ||
    stop "dist/$name is \"$built\", but app.properties says version $version; $build_first"

is_current() {
    case $1 in
        "$name" | README.txt | "$archive" | "$archive.sha256" | \
            "$name-$version-"*-x86_64.tar.gz | "$name-$version-"*-x86_64.tar.gz.sha256) return 0 ;;
        *) return 1 ;;
    esac
}

unwanted=() reasons=() kept=()
add() { unwanted+=("$1"); reasons+=("$2"); }

[[ ! -d target ]] || add "$PWD/target" "compiled files, and pictures from the tests"
while IFS= read -r -d '' path; do
    file=${path##*/}
    if ! is_current "$file"; then
        add "$path" "not from the current version, $version"
        continue
    fi
    kept+=("$path")
    if [[ $file == *.tar.gz ]]; then
        (cd dist && sha256sum --quiet -c "$file.sha256" >/dev/null 2>&1) ||
            stop "dist/$file does not match its checksum; build again with scripts/build_app.sh"
    fi
done < <(find "$PWD/dist" -mindepth 1 -maxdepth 1 -print0 | sort -z)
while IFS= read -r -d '' path; do
    add "$path" "backup file"
done < <(find "$PWD" \( -path "$PWD/target" -o -path "$PWD/dist" -o -name .git \) -prune -o \
    -type f \( -name '*~' -o -name '*.swp' -o -name '*.orig' -o -name '*.rej' -o -name '*.rs.bk' \) -print0)
# Named by scripts/headless.sh, which removes them itself unless it is killed.
if [[ -d ${XDG_RUNTIME_DIR:-} ]] && ! pgrep -f '^bash .*headless\.sh' >/dev/null; then
    while IFS= read -r -d '' path; do
        add "$path" "left by an interrupted test"
    done < <(find "$XDG_RUNTIME_DIR" -mindepth 1 -maxdepth 1 -type d -user "$EUID" -name 'mXterm-test.*' -print0)
fi

# The images that build_app.sh and test-distros.sh start from.
downloaded_names() {
    local line tests test
    echo docker.io/library/rust:1.97-trixie
    for line in "${SYSTEMS[@]}"; do
        read -r _ _ _ tests <<<"$line"
        for test in $tests; do
            case $test in
                rocky*) echo "quay.io/rockylinux/rockylinux:${test#rocky}" ;;
                alma*) echo "docker.io/library/almalinux:${test#alma}" ;;
                fedora*) echo "registry.fedoraproject.org/fedora:${test#fedora}" ;;
                debian*) echo "docker.io/library/debian:${test#debian}" ;;
                ubuntu*) echo "docker.io/library/ubuntu:${test#ubuntu}" ;;
                arch) echo docker.io/library/archlinux:latest ;;
                tumbleweed) echo registry.opensuse.org/opensuse/tumbleweed:latest ;;
            esac
        done
    done
}

images=() image_sizes=() downloads=()
if command -v podman >/dev/null; then
    downloaded=$(downloaded_names)
    all_images=$(podman images --format '{{.Repository}}:{{.Tag}} {{.Size}}') || stop "podman does not work"
    while read -r image size; do
        if [[ $image =~ ^localhost/($name-distro-[a-z0-9.]+|mxterm-builder):latest$ ]]; then
            images+=("$image")
            image_sizes+=("$size")
            container=$(podman ps --all --quiet --filter "ancestor=$image" | head -n 1)
            [[ -z $container ]] ||
                stop "the image $image is in use by the container $container."$'\n'"If no build is running, it was left by an interrupted one; delete it with: podman rm --force $container"
        elif [[ -n $image && $'\n'$downloaded$'\n' == *$'\n'"$image"$'\n'* ]]; then
            downloads+=("$image")
        fi
    done <<<"$all_images"
fi

# size PATH, such as 4.0G. Files of the test SSH server can be unreadable.
size() { { du -sh -- "$1" 2>/dev/null || true; } | cut -f1; }
# In KB. The images can be on another disk.
free_space() {
    local folders=(.)
    ((${#images[@]} == 0)) || folders+=("$(podman info --format '{{.Store.GraphRoot}}')")
    df --output=source,avail "${folders[@]}" | tail -n +2 | sort -u | awk '{ sum += $NF } END { print sum }'
}

before=$(free_space)
if [[ $mode == list ]]; then
    echo "This would be deleted:"
else
    echo "Deleting:"
fi
((${#unwanted[@]} + ${#images[@]} > 0)) || echo "  nothing, all is clean"
for i in "${!unwanted[@]}"; do
    path=${unwanted[i]}
    printf '  %7s  %s  (%s)\n' "$(size "$path")" "${path#"$PWD"/}" "${reasons[i]}"
    [[ $mode == delete ]] || continue
    # Files made by the test SSH server can belong to a mapped user.
    rm -rf --one-file-system -- "$path" 2>/dev/null ||
        unshare --map-auto --map-root-user rm -rf --one-file-system -- "$path" ||
        fail "could not delete $path; the rest of the list was not deleted"
done
if ((${#images[@]} > 0)); then
    echo "  Container images made by the full build; they share parts, so the sum is smaller:"
    for i in "${!images[@]}"; do
        printf '  %7s  %s\n' "${image_sizes[i]}" "${images[i]%:latest}"
    done
    if [[ $mode == delete ]]; then
        podman rmi "${images[@]}" >/dev/null || fail "an image could not be deleted; the files above were"
    fi
fi

echo
echo "Kept in dist/, $built:"
for path in "${kept[@]}"; do
    printf '  %7s  %s\n' "$(size "$path")" "${path#"$PWD"/}"
done
if ((${#downloads[@]} > 0)); then
    echo
    echo "Kept, as other programs may use them: downloaded container images. To delete them too:"
    echo "  podman rmi ${downloads[*]}"
fi
echo
if [[ $mode == list ]]; then
    echo "Nothing was deleted. To delete it, run: scripts/cleanup_unwanted.sh"
elif ((${#unwanted[@]} + ${#images[@]} > 0)); then
    freed=$(($(free_space) - before))
    ((freed > 0)) || freed=0
    echo "Done. About $(numfmt --from-unit=1024 --to=si --suffix=B "$freed") of disk space were freed."
else
    echo "Done. There was nothing to delete."
fi
