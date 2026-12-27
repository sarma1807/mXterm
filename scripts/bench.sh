#!/usr/bin/env bash
# Memory, startup and idle measurements. Run it through scripts/build_app.sh bench.
set -euo pipefail
app=$1
script=$(mktemp)
text=$(mktemp)
trap 'rm -f "$script" "$text"' EXIT

# The window shown at the start would be measured as well.
config=$XDG_CONFIG_HOME/$(sed -n 's/^APP_ID=//p' app.properties)
mkdir -p "$config"
printf 'version = 3\n[settings]\nshow_about_at_start = false\n' >"$config/config.toml"

start() {
    printf '%s\n' "$@" >"$script"
    MXTERM_START_NS=$(date +%s%N) MXTERM_SCRIPT=$script timeout 60 "$app" 2>/dev/null
}

echo "Startup, five runs (first may be cold; target under 300 ms):"
for _ in 1 2 3 4 5; do start "wait 300" quit; done | sed 's/first-frame-ms \(.*\)/  \1 ms/'

echo "Memory in kB, without child processes:"
new="action win.new-tab"
start "wait 1500" "mem one-tab" "$new" "$new" "$new" "$new" "$new" "wait 1500" "mem six-tabs" quit | grep ^mem | sed 's/^/  /'

echo "Leak check, 100 tabs opened and closed (terminals must return to 1):"
start "wait 1000" "churn 20" "wait 500" "mem after-20" "churn 80" "wait 1000" "mem after-100" quit |
    grep ^mem | sed 's/^/  /'

echo "Heavy output, a 500 MB file shown with cat:"
# Prepared first, so that only the terminal is timed.
head -c 495000000 /dev/zero | tr '\0' x | fold -w 99 >"$text"
start "wait 1000" "mem before" \
    "type cat $text; echo finished-\$((40 + 2))\\n" \
    "until finished-42" "wait 1000" "mem after" quit | grep -E '^(mem|until)' |
    sed 's/^/  /'

echo "Idle processor time over 5 s (target 0):"
start "wait 2000" cpu "wait 5000" cpu quit | awk '/^cpu/ { if (n++) print "  " $2 - last " ms"; last = $2 }'
