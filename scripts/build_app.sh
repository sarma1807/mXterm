#!/usr/bin/env bash
# Builds the app. docs/mXterm-build-app.md explains it in detail.
#
# Before the first build, once per computer:  scripts/setup-dev.sh
#
# Builds, whose results are in dist/:
#   scripts/build_app.sh          The files to publish: all checks and tests, then an
#                                 archive for each Linux system in scripts/systems.sh, each
#                                 tested on its system in a container. dist/ only changes
#                                 if all pass.
#   scripts/build_app.sh quick    Only for this computer (Rocky Linux 10), without any
#                                 tests. Empties dist/, including the files to publish.
#
# While developing; these leave dist/ alone:
#   scripts/build_app.sh run      development build, then start the app
#   scripts/build_app.sh dev      development build
#   scripts/build_app.sh check    formatting, clippy lints, known vulnerabilities, licence texts
#   scripts/build_app.sh test     unit, integration and UI tests
#   scripts/build_app.sh bench    memory and startup benchmark, on a hidden display
#
# Repeating single tests of the full build, with the archives that are in dist/:
#   scripts/build_app.sh test-launcher
#                                 what their start script says
#   scripts/build_app.sh test-distros [SYSTEM...]
#                                 the app on their systems, or only on some, such as fedora42
#
# Other:
#   scripts/build_app.sh clean    delete target/ and dist/ completely
#   scripts/build_app.sh help     show this text
#
# The two builds and "dev" save everything they print, and the details that they do not
# show, in logs/buildLog_YYYYMMDD-HHMMSS.log, a new file each time. No command deletes them.
#
# Run it as your normal user, without sudo. The full build and "test" first check that
# scripts/setup-dev.sh has installed everything, and stop if not. All but "clean" keep
# target/, so that repeating them is fast; scripts/cleanup_unwanted.sh deletes it.
set -euo pipefail
self=$(readlink -f "$0")
cd "$(dirname "$self")/.."

fail() { echo "error: $*" >&2; exit 1; }
step() { current_step=$*; printf '\n== %s ==\n' "$*"; }

# The scripts expect the compiled files here, not in a folder from your own settings.
export CARGO_TARGET_DIR=$PWD/target

# For the message when a build stops.
current_step=
dist_state="dist/ was not changed."
builder_container=mxterm-build-$$
portable= # the process that starts it
portable_log= # what it prints, until that is in the log of the build

# In the log of the build only, as the terminal shows it just when something fails.
keep_portable_log() {
    [[ -n $portable_log ]] || return 0
    { printf '\n-- Output of compiling the version for other systems --\n'
        cat "$portable_log"
        printf -- '-- End of that output --\n'; } >>"$BUILD_APP_LOG"
    rm "$portable_log"
    portable_log=
}

# stop_children PROCESS: compilers in the background do not notice Ctrl+C.
stop_children() {
    local child
    for child in $(pgrep -P "$1"); do
        stop_children "$child"
        kill "$child" 2>/dev/null || true
    done
}

finish() {
    local status=$?
    trap - EXIT
    trap '' INT
    ((status != 0)) || exit 0
    stop_children $$
    # Otherwise the container would go on compiling. The job goes first, as it may be
    # just about to start the container.
    if [[ -n $portable ]]; then
        wait "$portable" 2>/dev/null || true
        podman rm --force --ignore --time 0 "$builder_container" >/dev/null 2>&1 || true
    fi
    keep_portable_log || true
    [[ -z $current_step ]] ||
        printf '\nStopped at the step "%s". The reason is above. %s\n' "$current_step" "$dist_state" >&2
    exit "$status"
}

# property and archive_name. build.rs has validated app.properties by the time they
# are used.
. scripts/systems.sh

NEEDED_GB=20

# Before anything is compiled or replaced.
require_readme() {
    [[ -s $README_TEXT ]] || fail "$README_TEXT is missing; the archives contain it as README.txt"
    local version
    version=$(property APP_VERSION)
    grep -qF "Version $version." "$README_TEXT" || fail "$README_TEXT does not say \"Version $version.\""
}

require_tools() {
    command -v cargo >/dev/null || fail "Rust is not installed; run scripts/setup-dev.sh"
    local module
    for module in gtk4 libadwaita-1 vte-2.91-gtk4 libsecret-1; do
        pkg-config --exists "$module" || fail "headers for $module are missing; run scripts/setup-dev.sh"
    done
}

# Tests are skipped when their tools are missing, which is easy to overlook.
require_everything() {
    step "Checking this machine"
    scripts/setup-dev.sh --check || fail "this computer is not ready; run scripts/setup-dev.sh, then try again"
}

# About 4 GB are downloaded. The images take 12 GB in the end, and target/ takes 4 GB.
require_space() {
    podman image exists localhost/mxterm-builder && return
    local folder free
    for folder in "$PWD" "$(podman info --format '{{.Store.GraphRoot}}')"; do
        free=$(df --output=avail --block-size=1G "$folder" | tail -n 1)
        ((free >= NEEDED_GB)) || fail "the first full build needs $NEEDED_GB GB of free space, but $folder has ${free// /} GB"
    done
    echo "The first full build downloads about 4 GB, once. It takes 15 minutes on a fast computer with"
    echo "a fast connection, and much longer on others."
}

# The released program. The remapping keeps your home folder out of it; the last one
# that matches is used.
cargo_release() {
    local flags=(-C target-cpu=x86-64-v3 "--remap-path-prefix=$HOME=/home" "--remap-path-prefix=$PWD=/src")
    CARGO_ENCODED_RUSTFLAGS=$(IFS=$'\x1f'; echo "${flags[*]}") cargo build --locked --release "$@"
}

# The same for every 64-bit processor, and once more with the driver for the tests.
# Not possible on Rocky Linux itself, whose Rust library needs an x86-64-v3 processor.
# Debian 13 has the oldest libraries of the systems that get this build.
build_portable() {
    local image=localhost/mxterm-builder
    podman build --tag "$image" - <<'END'
FROM docker.io/library/rust:1.97-trixie
RUN apt-get update && apt-get install -y --no-install-recommends libgtk-4-dev \
    libadwaita-1-dev libvte-2.91-gtk4-dev libsecret-1-dev && rm -rf /var/lib/apt/lists/*
END
    mkdir -p target/portable
    podman run --rm --name "$builder_container" --security-opt label=disable --workdir /src \
        --volume "$PWD:/src:ro" --volume "$PWD/target/portable:/target" \
        --env CARGO_BUILD_JOBS=4 --env CARGO_TARGET_DIR=/target --env CARGO_HOME=/target/cargo-home \
        --env RUSTFLAGS="-C target-cpu=x86-64 --remap-path-prefix=/target/cargo-home=/cargo" \
        "$image" bash -c 'cargo build --locked --release &&
            cargo build --locked --profile bench-ui --features dev-hooks'
}

# Everything, and then an archive for each system. dist/ is only changed when all
# tests on all systems have passed.
build_for_all_systems() {
    local untested=$PWD/target/untested
    step "Compiling both versions and checking"
    # One waits for the network at first, while the other one compiles.
    portable_log=$(mktemp)
    build_portable >"$portable_log" 2>&1 & portable=$!
    compile_and_check
    step "Waiting for the version for other systems"
    echo "It is compiled in a container. The first time, this takes several minutes."
    if ! wait "$portable"; then
        cat "$portable_log"
        rm "$portable_log"
        portable_log=
        fail "the version for other systems was not built"
    fi
    portable=
    keep_portable_log
    step "Testing"
    run_tests
    step "Packing"
    rm -rf "$untested"
    scripts/pack_release.sh "$untested"
    step "Testing the start script"
    scripts/test-launcher.sh "$untested/$(archive_name rocky10)"
    step "Testing on every system"
    echo "Each system reports when it is done. The first time, this takes several minutes."
    scripts/test-distros.sh "$untested"
    step "Replacing the files in dist/"
    empty_dist
    build_release
    mv "$untested"/* dist/
    rmdir "$untested"
    (cd dist && sha256sum --quiet -c -- *.sha256)
    echo
    echo "Files to publish, in $PWD/dist:"
    (cd dist && ls -- *.tar.gz *.sha256 README.txt)
    echo
    echo "Pictures of each system: $PWD/target/shots-distros"
    echo "To start it here:        dist/$(property APP_COMPILE_NAME)"
}

empty_dist() {
    dist_state="dist/ is incomplete; build again."
    mkdir -p dist
    find dist -mindepth 1 -delete
}

build_release() {
    cargo_release
    local name
    name=$(property APP_COMPILE_NAME)
    mkdir -p dist
    install -m 755 target/release/mXterm "dist/$name"
    echo "Built dist/$name: $("dist/$name" --version)"
}

# For testing the archives again.
require_files() {
    local file
    for file in "$@"; do
        [[ -e $file ]] || fail "$file does not exist; it is made by the full build, scripts/build_app.sh"
    done
}

run_tests() {
    cargo test --locked
    cargo build --locked --profile bench-ui --features dev-hooks
    scripts/ui-test.sh target/bench-ui/mXterm
}

# Compiles and checks everything at once, sharing the processor cores: the final
# program mostly waits for one long step. Tests run later, undisturbed.
compile_and_check() {
    local jobs=$((($(nproc) + 2) / 3)) pids=() pid failed=false
    cargo_release -j "$jobs" & pids+=($!)
    cargo build --locked --profile bench-ui --features dev-hooks -j "$jobs" & pids+=($!)
    (
        export CARGO_BUILD_JOBS=$jobs
        cargo test --locked --no-run
        run_checks
    ) & pids+=($!)
    for pid in "${pids[@]}"; do wait "$pid" || failed=true; done
    ! $failed || fail "compiling or checking failed; see the messages above"
}

build_quick() {
    step "Compiling"
    cargo_release
    # Only now, so that a failed build does not cost the last working program.
    step "Replacing the files in dist/"
    empty_dist
    build_release
    build_archive
    echo
    show_result
}

show_result() {
    local name archive
    name=$(property APP_COMPILE_NAME)
    archive=$name-$(property APP_VERSION)-$(uname -m).tar.gz
    echo "Final program: $PWD/dist/$name"
    echo "Archive:       $PWD/dist/$archive"
    echo "Checksum:      $PWD/dist/$archive.sha256"
    echo "To start it:   dist/$name"
    echo "Nothing was tested. For files to publish, run scripts/build_app.sh"
}

build_archive() {
    local name folder archive
    name=$(property APP_COMPILE_NAME)
    folder=$name-$(property APP_VERSION)
    archive=$folder-$(uname -m).tar.gz
    rm -rf "dist/$folder"
    mkdir "dist/$folder"
    install -m 755 "dist/$name" "dist/$folder/$name"
    install -m 644 "$README_TEXT" "dist/$folder/README.txt"
    scripts/third_party_licenses.py >"dist/$folder/THIRD-PARTY-LICENSES.txt"
    chmod 644 "dist/$folder/THIRD-PARTY-LICENSES.txt"
    # The files are at the top level of the archive, without a folder around them.
    # Fixed order, owner and time: the same program gives the same archive.
    tar --sort=name --owner=0 --group=0 --numeric-owner \
        --mtime="$(property APP_VERSION_DATE) 00:00Z" \
        -C "dist/$folder" -cf - "$name" README.txt THIRD-PARTY-LICENSES.txt | gzip -n9 >"dist/$archive"
    rm -rf "dist/$folder"
    (cd dist && sha256sum "$archive" >"$archive.sha256")
}

run_checks() {
    cargo fmt --check
    cargo clippy --locked --all-targets --all-features -- -D warnings
    PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
    command -v cargo-audit >/dev/null || fail "cargo-audit is not installed; run scripts/setup-dev.sh"
    cargo audit --deny warnings
    # Fails when a library comes without a licence text.
    scripts/third_party_licenses.py >/dev/null
}

command=${1:-everything}
[[ $# -le 1 || $command == test-distros ]] || fail "expected one command (try scripts/build_app.sh help)"
case $command in
    clean) cargo clean; rm -rf dist; exit ;;
    help | -h | --help) sed -n '2,/^set/s/^# \{0,1\}//p' "$self"; exit ;;
esac
[[ $EUID -ne 0 ]] || fail "run this as your normal user, without sudo"
require_tools
# show_time SECONDS_SINCE_1970: such as 27 Dec 2026, 14:30:05
show_time() { LC_ALL=C date -d "@$1" '+%d %b %Y, %H:%M:%S'; }

# show_duration SECONDS: such as 1 h 2 min 5 s
show_duration() {
    local text="$(($1 % 60)) s"
    (($1 < 60)) || text="$(($1 / 60 % 60)) min $text"
    (($1 < 3600)) || text="$(($1 / 3600)) h $text"
    echo "$text"
}

# One build at a time: a full build deletes what another one would be using. The command
# runs once more inside this, without the lock, so that nothing it leaves running keeps it.
if [[ -z ${BUILD_APP_LOCKED:-} ]]; then
    exec 9<app.properties
    flock -n 9 || fail "another build_app.sh is still running"
    export BUILD_APP_LOCKED=1
    # After Ctrl+C, wait until the command has cleaned up and said where it stopped.
    trap : INT
    status=0
    if [[ ! $command =~ ^(everything|quick|dev)$ ]]; then
        "$self" "$@" 9<&- || status=$?
        exit "$status"
    fi
    # Builds also save all they print.
    mkdir -p logs
    started=$(date +%s)
    BUILD_APP_LOG=$PWD/logs/buildLog_$(date -d "@$started" +%Y%m%d-%H%M%S).log
    export BUILD_APP_LOG
    exec 8> >(exec tee -ai "$BUILD_APP_LOG" 9<&-)
    saving=$!
    "$self" "$@" >&8 2>&1 8>&- 9<&- || status=$?
    exec 8>&-
    # After a failure, tests in the background may still be ending. Do not wait long for them.
    if ((status != 0)); then
        for _ in {1..50}; do kill -0 "$saving" 2>/dev/null || break; sleep 0.1; done
        kill "$saving" 2>/dev/null || true
    fi
    wait "$saving" || true
    ended=$(date +%s)
    case $status in
        0) result=successful ;;
        130) result=cancelled ;;
        *) result=failed ;;
    esac
    {
        echo
        echo "Build started:  $(show_time "$started")"
        echo "Build ended:    $(show_time "$ended")"
        echo "Time taken:     $(show_duration $((ended - started)))"
        echo "Result:         $result"
    } | tee -ai "$BUILD_APP_LOG"
    echo "Full log:       $BUILD_APP_LOG"
    exit "$status"
fi
trap finish EXIT
trap 'exit 130' INT
case $command in
    quick)
        require_readme
        build_quick
        ;;
    everything)
        command -v podman >/dev/null || fail "podman is not installed; run scripts/setup-dev.sh"
        require_readme
        require_everything
        require_space
        build_for_all_systems
        ;;
    test-launcher)
        archive=dist/$(archive_name rocky10)
        require_files "$archive"
        scripts/test-launcher.sh "$archive"
        ;;
    test-distros)
        require_files "dist/$(archive_name rocky10)" target/bench-ui/mXterm target/portable/bench-ui/mXterm
        scripts/test-distros.sh dist "${@:2}"
        ;;
    dev) cargo build --locked ;;
    run) cargo run --locked ;;
    test) require_everything; step "Testing"; run_tests ;;
    check) run_checks ;;
    bench)
        cargo build --locked --profile bench-ui --features dev-hooks
        scripts/headless.sh scripts/bench.sh target/bench-ui/mXterm
        ;;
    *) fail "unknown command $command (try scripts/build_app.sh help)" ;;
esac; exit
