#!/usr/bin/env bash
# Tests the real app against a real SSH server. Run it through scripts/build_app.sh test.
#   scripts/ui-test.sh APP [SCENARIO...]
set -uo pipefail
cd "$(dirname "$(readlink -f "$0")")/.."
app=$(realpath "$1")
shift
password='S3cret pass"x'
app_id=$(sed -n 's/^APP_ID=//p' app.properties)

setup() {
    mkdir -p "$XDG_CONFIG_HOME/$app_id"
    cat >"$XDG_CONFIG_HOME/$app_id/config.toml" <<EOF
version = 1
[settings]
local_session_added = true
show_about_at_start = false
[[sessions]]
id = "lab"
name = "Test server"
folder = "Lab"
host = "testalias"
user = "tester"
[[sessions]]
id = "key"
name = "Key login"
host = "testalias"
user = "tester"
key_file = "$TEST_SSH_FOLDER/user_key"
[[sessions]]
id = "down"
name = "Nothing there"
host = "127.0.0.1"
port = 1
[[sessions]]
id = "bad"
name = "Hostile"
host = "-oProxyCommand=touch $XDG_RUNTIME_DIR/hostile"
EOF
    printf 'Host testalias\n  HostName 127.0.0.1\n  Port %s\n' "$TEST_SSH_PORT" >~/.ssh/config
    echo "[127.0.0.1]:$TEST_SSH_PORT $(cut -d' ' -f1,2 "$TEST_SSH_FOLDER/host_key.pub")" \
        >~/.ssh/known_hosts
}

# The commands go through a file: they contain the password that must not show up
# in any environment.
drive() {
    local script
    script=$(mktemp "$HOME/.ssh/script.XXXX")
    printf '%s\n' "$@" >"$script"
    if MXTERM_SCRIPT=$script timeout 60 "$app" 2>"$XDG_RUNTIME_DIR/stderr"; then
        # GTK found a widget of an impossible size.
        ! grep -a 'sizes must be >= 0' "$XDG_RUNTIME_DIR/stderr"
        return
    fi
    grep -a panicked -A1 "$XDG_RUNTIME_DIR/stderr"
    return 1
}
fail() { echo "  $*"; exit 1; }

scenario_tabs_and_splits() {
    drive "wait 800" "expect tabs 1" "action win.new-tab" "wait 500" "expect tabs 2" \
        "action win.split-right" "wait 300" "action win.split-down" "wait 300" "expect panes 3" \
        "type exit\\n" "wait 500" "expect panes 2" "action win.close-pane" "wait 300" \
        "expect panes 1" "action win.close-pane" "wait 500" "expect tabs 1" "expect live-panes 1" \
        "type echo renderer=[\$GSK_RENDERER]\\n" "until renderer=[]" quit
}

scenario_dialogs_and_windows_are_freed() {
    # Each is opened and closed, and nothing of it may stay in memory.
    drive "wait 800" "expect-freed win.preferences" "expect-freed win.about" \
        "expect-freed win.shortcuts" "expect-freed win.new-session" \
        "expect-freed win.edit-session lab" "expect-freed win.delete-session lab" \
        "expect-freed win.new-incus-host-in Lab" "expect-freed win.new-folder-in Lab" \
        "expect-freed win.delete-folder Lab" "expect-freed app.new-window" "expect dialogs 0" quit
}

scenario_copy_with_mouse_and_ctrl_c() {
    # The same word is wherever the pointer is, and the program notes each Ctrl+C that it gets.
    local run=$XDG_RUNTIME_DIR/ran word
    word=$(printf 'mark%.0s' {1..15})
    drive "wait 800" "type clear; (trap 'echo stop >>$run' INT; for i in {1..60}; do echo $word; done; while :; do sleep 0.1; done)\\n" \
        "until-clipboard $word" "set-clipboard other" "until-clipboard $word" "wait 2500" quit &
    local app=$!
    sleep 1.8
    # A double click selects the word and copies it. The first Ctrl+C copies it again, and
    # the other two are for the program.
    scripts/fake-input.py move:-300,0 drag:0,0 drag:0,0 pause pause ctrl:key:46 pause \
        ctrl:key:46 pause ctrl:key:46 || { kill $app; fail "could not use the mouse"; }
    wait $app || return
    received stop 2
}

scenario_paste_with_ctrl_v_and_shift_insert() {
    # In one terminal, and in two at once. The key that the menu had before still works.
    local run=$XDG_RUNTIME_DIR/ran mode pid
    for mode in "wait 1" "action win.multi-exec"; do
        drive "wait 800" "action win.new-tab" "wait 400" "action win.split-view" "wait 300" "$mode" \
            "set-clipboard echo pasted >>$run" "wait 3000" "press <Ctrl><Shift>v" "wait 300" \
            "type \\n" "wait 500" quit &
        pid=$!
        sleep 2
        scripts/fake-input.py ctrl:key:47 pause key:28 pause shift:key:110 pause key:28 ||
            { kill $pid; fail "could not use the keyboard"; }
        wait $pid || return
    done
    # Three times in one terminal, and three times in both.
    received pasted 9
}

scenario_text_is_saved_to_a_file() {
    # The dialog suggests the folder for documents, which is a temporary one here.
    local folder=$XDG_RUNTIME_DIR/documents files long
    mkdir "$folder"
    echo "XDG_DOCUMENTS_DIR=\"$folder\"" >"$XDG_CONFIG_HOME/user-dirs.dirs"
    long=$(printf 'long%.0s' {1..100})
    drive "wait 800" "action win.open-session key" "until \$" \
        "type for i in \$(seq 3000); do echo line-\$i; done; echo $long; echo the-\$((40+2))nd\\n" \
        "until the-42nd" "press <Ctrl><Shift>s" "press <Ctrl><Shift>s" "wait 6000" quit &
    local app=$!
    sleep 4
    scripts/fake-input.py key:28 || { kill $app; fail "could not use the keyboard"; }
    wait $app || return
    files=("$folder"/*)
    ((${#files[@]} == 1)) && [[ ${files[0]##*/} == "Key login 2"*.txt ]] || fail "found ${files[*]}"
    # Everything, although most of it has scrolled away, and the long line in one piece.
    diff <(seq -f line-%g 3000) <(grep -x 'line-[0-9]*' "${files[0]}") >/dev/null || fail "lines are missing"
    grep -qx "$long" "${files[0]}" && grep -qx the-42nd "${files[0]}" || fail "the end is missing"
}

scenario_scrollback_is_cleared() {
    # Only the prompt stays, with what was typed there, and new text is kept again as before.
    local run=$XDG_RUNTIME_DIR/cleared found
    drive "wait 800" "action win.open-session key" "until \$" \
        "type for i in \$(seq 500); do echo old-\$i; done; echo end-\$((40+2))\\n" "until end-42" \
        "type echo kept-\$((40+" "wait 300" "all-text" "action win.clear-scrollback" "wait 300" \
        "action win.clear-scrollback" "wait 300" "all-text" "type 4))\\n" "until kept-44" \
        "type for i in \$(seq 500); do echo new-\$i; done; echo end-\$((40+3))\\n" "until end-43" \
        "all-text" quit >"$run" || { tail -3 "$run"; return 1; }
    # The old text is only there before, the typed text before, after and at the end.
    found=$(for word in old-1 old-500 end-42 new-1; do grep -cx "$word" "$run"; done | xargs)
    [[ $found == "1 1 1 1" ]] || fail "found $found"
    (($(grep -c 'echo kept-\$((40+' "$run") == 3)) || fail "the typed text is lost"
    # A few lines that all fit on the screen, and a program that uses all of it.
    seq -f 'page-%g' 300 >~/.ssh/pages
    drive "wait 800" "type echo short-\$((40+2))\\n" "until short-42" "action win.clear-scrollback" \
        "wait 400" "all-text" "type less ~/.ssh/pages\\n" "until page-9" \
        "action win.clear-scrollback" "wait 600" "text" "type q" "wait 300" \
        "type echo back-\$((40+2))\\n" "until back-42" quit >"$run" || { tail -3 "$run"; return 1; }
    ! grep -x short-42 "$run" || fail "a short text is not cleared"
    grep -qx page-1 "$run" && grep -qx page-9 "$run" || fail "the program did not draw its screen again"
}

# start_drive COMMANDS: the same in the background, for using the mouse and keyboard meanwhile.
start_drive() { drive "$@" & driven=$!; }
# input DELAY STEPS: STEPS are for fake-input.py, that many seconds after the start.
input() {
    sleep "$1"
    scripts/fake-input.py "${@:2}" || { kill $driven; fail "could not use the mouse or keyboard"; }
}

scenario_about_is_in_the_middle_of_the_screen() {
    # Its close button is where that puts it, whatever the size of the window behind it.
    local size driven
    for size in "1100 700" "700 420"; do
        start_drive "wait 800" "size $size" "wait 300" "press F1" "wait 300" "expect dialogs 1" \
            "wait 2200" "expect dialogs 0" quit
        input 1.8 move:-14,-144 drag:0,0
        wait $driven || fail "not with a window of $size"
    done
}

scenario_only_the_mouse_copies_by_itself() {
    # Neither selecting all, nor finding, nor a click for a program that uses the mouse.
    local run=$XDG_RUNTIME_DIR/dragged word driven
    word=$(printf 'mark%.0s' {1..15})
    start_drive "wait 800" "type clear; for i in {1..60}; do echo $word; done; printf '\\033[?1000h'; cat >$run\\n" \
        "wait 300" "set-clipboard other" "action win.select-all" "wait 2000" "until-clipboard other" quit
    input 1.8 move:-300,0 drag:0,0
    wait $driven || fail "something else copied"
    # Dragging selects a part of the word, which is pasted into the file.
    start_drive "wait 800" "type clear; for i in {1..60}; do echo $word; done; cat >$run\\n" "wait 2500" \
        "press <Ctrl><Shift>v" "wait 200" "type \\n" "wait 300" quit
    input 1.8 move:-300,0 drag:200,0
    wait $driven || return
    grep -qxE '[mark]{10,50}' "$run" || fail "dragging copied $(<"$run")"
}

scenario_text_fields_keep_their_keys() {
    # Pasted into the search of the sidebar, which then shows less, and copied from there.
    local run=$XDG_RUNTIME_DIR/ran driven
    start_drive "wait 800" "type cat >$run\\n" "wait 200" "action win.select-all" \
        "set-clipboard Nothing there" "wait 2200" "sidebar" "expect sidebar-rows 1" \
        "set-clipboard other" "until-clipboard Nothing there" quit
    input 1.6 move:-560,-290 drag:0,0 pause ctrl:key:47 pause pause pause pause ctrl:key:30 ctrl:key:46
    wait $driven || return
    [[ ! -s $run ]] || fail "the terminal got it"
}

scenario_copy_and_paste_in_a_locked_terminal() {
    # Its text can be copied without stopping the programs in the others, which get what is pasted.
    local run=$XDG_RUNTIME_DIR/ran driven
    start_drive "wait 800" "type PS1=; trap 'echo stop >>$run' INT; while ! read -r a; do :; done; echo \$a >>$run\\n" \
        "action win.new-tab" "wait 400" "type PS1=; clear; echo text; cat >>$run\\n" "wait 300" \
        "action win.split-view" "action win.multi-exec" "wait 200" "press <Ctrl><Shift>l" \
        "action win.select-all" "wait 3800" quit
    input 2.2 ctrl:key:46 pause ctrl:key:47 pause key:28
    wait $driven || return
    grep -qx stop "$run" && fail "copying stopped a program"
    received text 1
}

scenario_saving_text_can_be_cancelled_or_fail() {
    local folder=$XDG_RUNTIME_DIR/documents driven
    mkdir "$folder"
    echo "XDG_DOCUMENTS_DIR=\"$folder\"" >"$XDG_CONFIG_HOME/user-dirs.dirs"
    # Escape, and then the dialog can be opened again, here for a connection that is lost.
    start_drive "wait 800" "action win.save-text" "wait 3500" "action win.open-session down" \
        "until Connection refused" "action win.save-text" "wait 3500" "expect dialogs 0" quit
    input 2.5 key:1
    [[ -z $(ls "$folder") ]] || { kill $driven; fail "it was saved after Escape"; }
    input 2.7 key:28
    wait $driven || return
    grep -q 'Connection refused' "$folder/Nothing there "*.txt || fail "the lost session was not saved"
    # The folder is gone when the user has chosen a name.
    start_drive "wait 800" "action win.save-text" "wait 4500" "expect dialogs 1" quit
    sleep 2
    rm -r "$folder"
    input 0.3 key:28
    wait $driven || fail "the failure was not shown"
}

scenario_clearing_leaves_other_terminals_alone() {
    local run=$XDG_RUNTIME_DIR/cleared
    drive "wait 800" "type clear; seq -f left-%g 100\\n" "until left-100" "action win.split-right" "wait 500" \
        "type clear; seq -f right-%g 100\\n" "until right-100" "action win.clear-scrollback" "wait 300" \
        "all-text" "action win.next-pane" "wait 200" "all-text" \
        "action win.open-session down" "until Connection refused" "wait 200" \
        "action win.clear-scrollback" "wait 300" "expect disconnected 1" "all-text" quit >"$run" || return
    ! grep -x 'right-[0-9]*' "$run" || fail "it was not cleared"
    (($(grep -cx 'left-[0-9]*' "$run") == 100)) || fail "the other one was cleared"
    ! grep 'Connection refused' <(grep -v ^until "$run") || fail "a lost connection was not cleared"
}

scenario_the_moved_shortcut_opens_a_new_session() {
    drive "wait 800" "press <Ctrl><Shift>d" "wait 400" "expect dialogs 1" "action window.close" \
        "wait 400" "expect dialogs 0" quit
}

scenario_text_size_over_ssh() {
    # Each terminal has its own size, and the server learns the new number of columns.
    drive "wait 800" "action win.open-session key" "until \$" "expect text-percent 100" \
        "type stty size | sed 's/.* /before=/'\\n" "until before=" \
        "press <Ctrl>plus" "expect text-percent 110" "press <Ctrl>equal" "press <Ctrl>KP_Add" \
        "press <Ctrl>plus" "press <Ctrl>plus" "press <Ctrl>plus" "expect text-percent 177" \
        "wait 500" "type stty size | sed 's/.* /after=/'\\n" "until after=" "wait 200" text \
        "press <Ctrl>0" "expect text-percent 100" "press <Ctrl>minus" "expect text-percent 91" \
        "press <Ctrl>KP_Subtract" "expect text-percent 83" "action win.new-tab" "wait 300" \
        "expect text-percent 100" quit >"$XDG_RUNTIME_DIR/output" || return
    local before after
    before=$(sed -n 's/^before=\([0-9]*\)$/\1/p' "$XDG_RUNTIME_DIR/output")
    after=$(sed -n 's/^after=\([0-9]*\)$/\1/p' "$XDG_RUNTIME_DIR/output")
    ((after > 0 && after < before)) || fail "the server saw $before columns, then $after"
}

scenario_text_size_with_the_mouse_wheel() {
    # Real input, by way of the hidden desktop: Ctrl and three steps up, Ctrl and one
    # step down, then two steps without Ctrl, which must only scroll.
    drive "wait 800" "until-text-percent 133" "until-text-percent 121" "wait 1500" \
        "expect text-percent 121" quit &
    local app=$!
    sleep 2
    scripts/fake-input.py ctrl:-1 ctrl:-1 ctrl:-1 pause ctrl:1 pause -1 1 ||
        { kill $app; fail "could not use the mouse"; }
    wait $app
}

scenario_a_session_for_this_computer_is_added_once() {
    local config=$XDG_CONFIG_HOME/$app_id/config.toml id
    rm "$config"
    # Also shown in the first window, and not added again at the next start.
    drive "wait 500" "until-sidebar This Computer" "expect sidebar-rows 1" quit || return
    drive "wait 500" "until-sidebar This Computer" "expect sidebar-rows 1" quit || return
    grep -q '^host = "localhost"' "$config" || fail "it was not saved: $(<"$config")"
    id=$(sed -n 's/^id = "\(.*\)"/\1/p' "$config")
    drive "wait 500" "action win.delete-session $id" "wait 300" "answer go" "wait 500" \
        "expect sidebar-rows 0" quit || return
    drive "wait 500" "expect sidebar-rows 0" quit
}

scenario_split_view_follows_the_tabs() {
    local none="expect split "
    drive "wait 800" "action win.split-view" "$none" "action win.open-session down" \
        "until Connection refused" "wait 300" "$none" "action win.close-pane" "wait 300" \
        "action win.open-session key" "until \$" "action win.close-pane" "wait 300" "answer go" \
        "wait 500" "expect tabs 1" "action win.split-view" "wait 200" "$none" \
        "type printf '\\033]0;first\\007'; cat\\n" "wait 300" \
        "action win.open-session down" "until Connection refused" "wait 300" \
        "action win.split-view" "wait 300" "expect split first | *Nothing there" split-sizes \
        "action win.open-session bad" "until host is not valid" "wait 300" \
        "expect split first | Nothing there | *Hostile" split-sizes \
        "action win.open-session key" "until \$" "wait 300" \
        "expect split first | Nothing there | Hostile | *Key login" split-sizes \
        "shot ${TEST_SHOT:-$XDG_RUNTIME_DIR/shot}" \
        "action win.open-session bad" "until host is not valid" "wait 300" "expect tabs 5" \
        "expect split first | Nothing there | Hostile (1) | *Hostile (2)" \
        "type exit\\n" "action win.close-pane" "wait 500" "expect tabs 4" \
        "expect split first | Nothing there | Hostile | *Key login" \
        "type exit\\n" "wait 700" "expect split first | Nothing there | *Hostile" \
        "action win.close-pane" "wait 500" "expect split first | *Nothing there" \
        "action win.close-pane" "wait 500" "expect tabs 1" "$none" "expect live-panes 1" quit \
        >"$XDG_RUNTIME_DIR/output" || { cat "$XDG_RUNTIME_DIR/output"; return 1; }
    cat "$XDG_RUNTIME_DIR/output"
    # Equal, but for the divider. The third of three is as wide as the two above it.
    grep '^sizes' "$XDG_RUNTIME_DIR/output" | awk '
        {
            split($2, first, "x")
            for (i = 2; i <= NF; i++) {
                split($i, size, "x")
                wide = NF == 4 && i == 4 ? 2 : 1
                dw = size[1] - wide * first[1]; dh = size[2] - first[2]
                if (dw < -3 || dw > 3 || dh < -3 || dh > 3) bad = 1
            }
        }
        END { exit bad || NR != 3 }' || fail "the spaces do not have the right sizes"
}

scenario_split_view_has_the_order_of_the_tabs() {
    # The keyboard stays with the tab that is moved, and entering text everywhere goes on.
    local run="$XDG_RUNTIME_DIR/ran" name script=("wait 800")
    for name in a b c d e; do
        [[ $name == a ]] || script+=("action win.new-tab" "wait 400")
        script+=("type PS1= PROMPT_COMMAND=; printf '\\033]0;$name\\007'\\n" "wait 300")
    done
    drive "${script[@]}" "select-tab 0" "action win.split-view" "wait 300" \
        "expect split *a | b | c | d" "action win.multi-exec" "move-tab 2" "wait 300" \
        "expect split b | c | *a | d" "expect multi-exec 1" "type echo all >>$run\\n" "wait 400" \
        "action win.multi-exec" "type echo \$\$ >>$run.a\\n" "wait 300" \
        "move-tab 0" "wait 300" "expect split *a | b | c | d" "type echo \$\$ >>$run.a\\n" \
        "wait 300" "select-tab 4" "wait 300" "expect split a | b | c | *e" \
        "move-tab 1" "wait 300" "expect split a | *e | b | c" \
        "shot ${TEST_SHOT:-$XDG_RUNTIME_DIR/shot}" \
        "action win.close-pane" "wait 500" "expect tabs 4" quit || return
    received all 4
    [[ $(wc -l <"$run.a") == 2 && $(sort -u "$run.a" | wc -l) == 1 ]] ||
        fail "the keyboard went to another terminal"
}

scenario_tabs_with_the_same_connection_are_numbered() {
    local bad=("action win.open-session bad" "until host is not valid" "wait 300")
    drive "wait 800" "type printf '\\033]0;first\\007'; cat\\n" "wait 300" "${bad[@]}" \
        "action win.split-view" "wait 300" "expect split first | *Hostile" \
        "${bad[@]}" "expect split first | Hostile (1) | *Hostile (2)" \
        "${bad[@]}" "expect split first | Hostile (1) | Hostile (2) | *Hostile (3)" \
        "shot ${TEST_SHOT:-$XDG_RUNTIME_DIR/shot}" \
        "select-tab 2" "wait 200" "action win.close-pane" "wait 500" \
        "expect split first | Hostile (1) | *Hostile (3)" \
        "${bad[@]}" "expect split first | Hostile (1) | Hostile (3) | *Hostile (2)" \
        "action win.close-pane" "wait 500" "action win.close-pane" "wait 500" \
        "expect split first | *Hostile" quit
}

# How many terminals ran `echo WORD >>FILE`.
received() { # WORD COUNT
    local count
    count=$(grep -cx "$1" "$XDG_RUNTIME_DIR/ran")
    ((count == $2)) || fail "$1 ran $count times instead of $2"
}

scenario_multi_execution_reaches_all_visible_terminals() {
    local run="$XDG_RUNTIME_DIR/ran" new=("action win.new-tab" "wait 400")
    # Five tabs, one of them hidden, and one of the visible ones with two terminals.
    # The first type is without the mode, the last ones are after it ended.
    drive "wait 800" "action win.multi-exec" "expect multi-exec 0" "${new[@]}" "${new[@]}" \
        "${new[@]}" "action win.split-right" "wait 400" "${new[@]}" "action win.split-view" \
        "wait 300" "type echo alone >>$run\\n" "wait 300" \
        "press <Ctrl><Shift>m" "expect multi-exec 1" "type echo four >>$run\\n" "wait 500" \
        "shot ${TEST_SHOT:-$XDG_RUNTIME_DIR/shot}" \
        "paste echo pasted >>$run" "wait 300" "type \\n" "wait 500" \
        "press <Ctrl><Shift>m" "expect multi-exec 0" "type echo off >>$run\\n" "wait 300" \
        "action win.multi-exec" "action win.split-right" "wait 400" "expect multi-exec 0" \
        "action win.multi-exec" "type echo five >>$run\\n" "wait 500" \
        "action win.new-tab" "wait 400" "expect multi-exec 0" \
        "action win.multi-exec" "action win.close-pane" "wait 400" "expect multi-exec 0" \
        "action win.multi-exec" "expect multi-exec 1" "action win.split-view" "wait 200" \
        "expect multi-exec 0" quit || return
    received alone 1
    received four 4
    received pasted 4
    received off 1
    received five 5
}

scenario_multi_execution_with_the_keyboard() {
    # Real keys: "p", "w", "d", Enter. The shells have a program named that. An arrow
    # brings it back. A question to each terminal must be answered to that one only.
    local run="$XDG_RUNTIME_DIR/ran"
    drive "wait 800" "type pwd() { echo key >>$run; }\\n" "action win.new-tab" "wait 400" \
        "type pwd() { echo key >>$run; }\\n" "wait 300" "action win.split-view" "wait 300" \
        "action win.multi-exec" "wait 4500" \
        "type clear; sleep 0.3; printf '\\033[6n'; IFS= read -rsd R -t 2 a; IFS= read -rsd R -t 1 b; echo \"answers=\${#a},\${#b}\" >>$run\\n" \
        "wait 2500" quit &
    local app=$!
    sleep 3.5
    scripts/fake-input.py key:25 key:17 key:32 key:28 pause key:103 key:28 ||
        { kill $app; fail "could not use the keyboard"; }
    wait $app || return
    cat "$run"
    received key 4
    received 'answers=[1-9],0' 2
}

scenario_multi_execution_leaves_out_locked_views() {
    local run="$XDG_RUNTIME_DIR/ran" name script=("wait 800")
    for name in a b c; do
        [[ $name == a ]] || script+=("action win.new-tab" "wait 400")
        script+=("type PS1= PROMPT_COMMAND=; printf '\\033]0;$name\\007'\\n" "wait 300")
    done
    # Locked by key; nothing gets in, not even while it is selected, and what is typed
    # then goes to the others. The same after moving it and in the next round.
    drive "${script[@]}" "action win.split-view" "wait 300" split-sizes \
        "press <Ctrl><Shift>m" "wait 200" split-sizes "expect split a | b | *c" \
        "type echo everywhere >>$run\\n" "wait 400" \
        "press <Ctrl><Shift>l" "expect split a | b | *c [locked]" \
        "type echo inside >>$run\\n" "wait 400" "select-tab 0" "wait 200" \
        "type echo outside >>$run\\n" "wait 400" "paste echo pasted >>$run" "wait 300" "type \\n" \
        "wait 400" "shot ${TEST_SHOT:-$XDG_RUNTIME_DIR/shot}" \
        "select-tab 2" "move-tab 0" "wait 300" "expect split *c [locked] | a | b" \
        "press <Ctrl><Shift>m" "expect split *c | a | b" "press <Ctrl><Shift>m" \
        "expect split *c [locked] | a | b" "select-tab 1" "wait 200" \
        "type echo again >>$run\\n" "wait 400" "select-tab 0" "press <Ctrl><Shift>l" \
        "expect split *c | a | b" "type echo unlocked >>$run\\n" "wait 400" quit \
        >"$XDG_RUNTIME_DIR/output" || { cat "$XDG_RUNTIME_DIR/output"; return 1; }
    received everywhere 3
    received inside 2
    received outside 2
    received pasted 2
    received again 2
    received unlocked 3
    [[ $(grep '^sizes' "$XDG_RUNTIME_DIR/output" | sort -u | wc -l) == 1 ]] ||
        fail "the locks changed the sizes: $(grep '^sizes' "$XDG_RUNTIME_DIR/output")"
}

scenario_views_are_locked_with_the_mouse() {
    # The button of the right one, which must not take the keyboard from the left one.
    drive "wait 800" "type printf '\\033]0;first\\007'; cat\\n" "wait 200" "action win.new-tab" \
        "wait 400" "type printf '\\033]0;second\\007'; cat\\n" "wait 300" "action win.split-view" \
        "select-tab 0" "action win.multi-exec" "wait 300" "expect split *first | second" \
        "wait 3500" "expect split *first | second [locked]" quit &
    local app=$!
    sleep 3.5
    scripts/fake-input.py move:374,-253 drag:0,0 ||
        { kill $app; fail "could not use the mouse"; }
    wait $app
}

scenario_the_locks_below_the_divider_can_be_clicked() {
    # Near the edges of the third one's button, where the divider used to take the clicks:
    # locked, unlocked and locked again.
    local new=("action win.new-tab" "wait 400")
    drive "wait 800" "${new[@]}" "${new[@]}" "${new[@]}" "action win.split-view" \
        "action win.multi-exec" "wait 300" split-sizes "watch-split 5000" split-sizes quit \
        >"$XDG_RUNTIME_DIR/output" &
    local app=$! locks
    sleep 3.5
    scripts/fake-input.py move:-60,54 drag:0,0 pause move:30,14 drag:0,0 pause drag:0,0 ||
        { kill $app; fail "could not use the mouse"; }
    wait $app || return
    cat "$XDG_RUNTIME_DIR/output"
    locks=$(grep '^split' "$XDG_RUNTIME_DIR/output" | sed 's/.*\[locked\].*/locked/; s/^split.*/open/' | uniq | xargs)
    [[ $locks == "open locked open locked" ]] || fail "the clicks led to: $locks"
    [[ $(grep '^sizes' "$XDG_RUNTIME_DIR/output" | sort -u | wc -l) == 1 ]] ||
        fail "the divider was moved"
}

scenario_locks_next_to_the_dividers_can_be_clicked() {
    # The outermost pixels, right of the first one's button and at the top of the third
    # one's. The last press is let go elsewhere, which must change nothing.
    local name script=("wait 800")
    for name in a b c d; do
        [[ $name == a ]] || script+=("action win.new-tab" "wait 400")
        script+=("type printf '\\033]0;$name\\007'; cat\\n" "wait 200")
    done
    drive "${script[@]}" "action win.split-view" "action win.multi-exec" "wait 300" split-sizes \
        "expect split a | b | c | *d" "wait 4500" split-sizes \
        "expect split a [locked] | b | c [locked] | *d" quit >"$XDG_RUNTIME_DIR/output" &
    local app=$!
    sleep 4.5
    scripts/fake-input.py move:-26,-250 drag:0,0 pause move:-19,296 drag:0,0 pause drag:-200,100 ||
        { kill $app; fail "could not use the mouse"; }
    wait $app || { cat "$XDG_RUNTIME_DIR/output"; return 1; }
    [[ $(grep '^sizes' "$XDG_RUNTIME_DIR/output" | sort -u | wc -l) == 1 ]] ||
        fail "the divider was moved"
}

scenario_locking_returns_the_keyboard_to_the_terminals() {
    # The search in the sidebar has it. Then the right one is locked, and "p" is typed.
    local run="$XDG_RUNTIME_DIR/ran"
    drive "wait 800" "type cat >>$run\\n" "action win.new-tab" "wait 400" "type cat >>$run\\n" \
        "wait 300" "action win.split-view" "select-tab 0" "action win.multi-exec" \
        "wait 4500" quit &
    local app=$!
    sleep 3.5
    scripts/fake-input.py move:-560,-290 drag:0,0 pause move:928,40 drag:0,0 pause key:25 key:28 ||
        { kill $app; fail "could not use the mouse"; }
    wait $app || return
    received p 1
}

scenario_the_last_unlocked_view_cannot_be_locked() {
    # Neither by key nor with the mouse. The mode ends when that one is closed, and when it
    # is turned on again, the selected one gets unlocked.
    local run="$XDG_RUNTIME_DIR/ran" name script=("wait 800")
    for name in a b c; do
        [[ $name == a ]] || script+=("action win.new-tab" "wait 400")
        script+=("type PS1= PROMPT_COMMAND=; pwd() { echo key >>$run; }; printf '\\033]0;$name\\007'\\n" "wait 200")
    done
    drive "${script[@]}" "action win.split-view" "action win.multi-exec" "wait 200" \
        "select-tab 0" "press <Ctrl><Shift>l" "select-tab 1" "press <Ctrl><Shift>l" \
        "expect split a [locked] | *b [locked] | c" "select-tab 2" "press <Ctrl><Shift>l" \
        "expect split a [locked] | b [locked] | *c" "shot ${TEST_SHOT:-$XDG_RUNTIME_DIR/shot}" \
        "wait 6500" "expect split a [locked] | b [locked] | *c" \
        "type echo last >>$run\\n" "wait 300" "action win.close-pane" "wait 500" \
        "expect multi-exec 0" "expect split a | *b" "action win.multi-exec" "expect multi-exec 1" \
        "expect split a [locked] | *b" "type echo again >>$run\\n" "wait 300" \
        "press <Ctrl><Shift>l" "expect split a [locked] | *b" "select-tab 0" \
        "press <Ctrl><Shift>l" "expect split *a | b" "press <Ctrl><Shift>l" \
        "expect split *a [locked] | b" quit &
    local app=$!
    sleep 4
    # In the middle of its lock, and at the top, next to the divider. Then in the search of
    # the sidebar and on the lock again, which returns the keyboard: "pwd" and Enter.
    scripts/fake-input.py move:368,58 drag:0,0 pause move:0,-12 drag:0,0 pause \
        move:-928,-336 drag:0,0 pause move:928,348 drag:0,0 pause key:25 key:17 key:32 key:28 ||
        { kill $app; fail "could not use the mouse"; }
    wait $app || return
    received key 1
    received last 1
    received again 1
}

scenario_locked_views_get_no_keys_when_moved_or_resized() {
    # Real keys and mouse: "p" is typed while the locked first tab is selected, after it was
    # dragged to the end of the tab bar, and after the window became narrow, which hides
    # the sidebar. An answer still reaches the program in it.
    local run="$XDG_RUNTIME_DIR/ran" name script=("wait 800")
    for name in a b c; do
        [[ $name == a ]] || script+=("action win.new-tab" "wait 400")
        script+=("type PS1= PROMPT_COMMAND=; pwd() { echo $name >>$run; }; printf '\\033]0;$name\\007'\\n" "wait 200")
    done
    drive "${script[@]}" "select-tab 0" \
        "type (sleep 2; printf '\\033[6n'; IFS= read -rsd R -t 2 x; echo \"answer=\${#x}\" >>$run)\\n" \
        "action win.split-view" "action win.multi-exec" "press <Ctrl><Shift>l" "wait 200" \
        "expect split *a [locked] | b | c" "wait 5500" "expect split b | c | *a [locked]" \
        "size 620 560" "wait 3500" "expect split b | c | *a [locked]" \
        "shot ${TEST_SHOT:-$XDG_RUNTIME_DIR/shot}" quit &
    local app=$!
    sleep 5
    # Keys 25 17 32 28 are "p", "w", "d" and Enter.
    { scripts/fake-input.py key:25 key:17 key:32 key:28 pause move:-300,-287 drag:560,0 pause \
        key:25 key:17 key:32 key:28 && sleep 1.5 &&
        scripts/fake-input.py key:25 key:17 key:32 key:28; } ||
        { kill $app; fail "could not use the mouse and keyboard"; }
    wait $app || return
    cat "$run"
    received a 0
    received b 3
    received c 3
    received 'answer=[1-9]' 1
}

scenario_multi_execution_leaves_out_disconnected_terminals() {
    local run="$XDG_RUNTIME_DIR/ran"
    drive "wait 800" "action win.open-session down" "until Connection refused" "wait 300" \
        "action win.open-session key" "until \$" "wait 500" "action win.split-view" "wait 300" \
        "action win.multi-exec" "type echo two\${SSH_CONNECTION:+-ssh} >>$run\\n" "wait 500" \
        "expect multi-exec 1" "reconnect" "expect multi-exec 0" quit || return
    received two 1
}

scenario_split_view_with_mouse_and_keyboard() {
    # The divider is dragged by 100 pixels, and Ctrl+Page Up goes to the other tab.
    drive "wait 800" "type printf '\\033]0;first\\007'; cat\\n" "wait 200" \
        "action win.open-session down" "until Connection refused" "action win.split-view" \
        "wait 300" "expect split first | *Nothing there" split-sizes "wait 4000" split-sizes \
        "expect split *first | Nothing there" quit >"$XDG_RUNTIME_DIR/output" &
    local app=$!
    sleep 2.5
    scripts/fake-input.py move:-22,0 drag:100,0 pause ctrl:key:104 ||
        { kill $app; fail "could not use the mouse"; }
    wait $app || { cat "$XDG_RUNTIME_DIR/output"; return 1; }
    cat "$XDG_RUNTIME_DIR/output"
    local before after
    { read -r _ before _; read -r _ after _; } < <(grep '^sizes' "$XDG_RUNTIME_DIR/output")
    before=${before%x*} after=${after%x*}
    ((after > before + 80 && after < before + 120)) || fail "dragged from $before to $after"
}

scenario_about_is_shown_at_the_start() {
    local config=$XDG_CONFIG_HOME/$app_id/config.toml step pid
    # Off, as in the other tests.
    drive "wait 800" "expect dialogs 0" quit || return
    sed -i '/^show_about_at_start/d' "$config"
    # Only for the first window. Afterwards the terminal has the keyboard.
    drive "wait 1000" "expect dialogs 1" "shot-popup ${TEST_SHOT:-$XDG_RUNTIME_DIR/shot}" \
        "wait 1200" "expect dialogs 1" "wait 1800" "expect dialogs 0" \
        "type echo back-\$((40+2))\\n" "until back-42" quit || return
    # Before it closes by itself: a key, a click on it, and a click on the window behind it.
    for step in "key:30" "move:-160,0 drag:0,0" "move:250,200 drag:0,0"; do
        drive "wait 900" "expect dialogs 1" "wait 1700" "expect dialogs 0" "expect tabs 1" quit &
        pid=$!
        sleep 1
        # shellcheck disable=SC2086 # one word for each step
        scripts/fake-input.py $step || { kill $pid; fail "could not use the mouse"; }
        wait $pid || fail "it was not closed by $step"
    done
    # Closing the window at once must not wait for it.
    drive "wait 800" "expect dialogs 1" close-window
}

scenario_starting_it_again_shows_the_same_window() {
    local pid
    # A window that was asked for is still added.
    drive "wait 3000" "expect windows 1" "expect tabs 1" "expect dialogs 0" \
        "action app.new-window" "wait 300" "expect windows 2" quit &
    pid=$!
    sleep 1.2
    timeout 5 "$app" 2>/dev/null || { kill $pid; fail "the second start did not end by itself"; }
    wait $pid
}

scenario_sidebar_can_be_resized() {
    local config=$XDG_CONFIG_HOME/$app_id/config.toml pid
    # The edge is dragged a little, then too far to both sides.
    drive "wait 800" "until-sidebar-width 275 275" "until-sidebar-width 380 400" \
        "until-sidebar-width 660 660" "until-sidebar-width 180 180" "wait 1500" quit &
    pid=$!
    sleep 1.5
    scripts/fake-input.py move:-438,0 drag:120,0 pause drag:600,0 pause move:-335,0 \
        drag:-600,0 || { kill $pid; fail "could not use the mouse"; }
    wait $pid || return
    grep -q '^sidebar_width = 180' "$config" || fail "it was not saved: $(<"$config")"
    # Used at the next start, also after hiding it, and reduced in a small window.
    sed -i 's/^sidebar_width = .*/sidebar_width = 500/' "$config"
    drive "wait 800" "until-sidebar-width 500 500" "action win.toggle-sidebar" "wait 400" \
        "action win.toggle-sidebar" "wait 400" "until-sidebar-width 500 500" \
        "shot ${TEST_SHOT:-$XDG_RUNTIME_DIR/shot}" "size 750 500" "until-sidebar-width 450 450" \
        "size 1100 700" "until-sidebar-width 500 500" quit || return
    grep -q '^sidebar_width = 500' "$config" || fail "a small window changed the saved width"
}

scenario_shortcuts_window_has_no_warnings() {
    drive "wait 500" "action win.shortcuts" "wait 700" quit
}

scenario_main_menu_and_its_shortcuts() {
    # Each option leads to something, and the keys that only the menu had before work.
    local run=$XDG_RUNTIME_DIR/reconnected
    drive "wait 800" main-menu "press <Ctrl>comma" "wait 400" "press <Ctrl>comma" "wait 300" \
        "expect dialogs 1" "action window.close" "wait 400" "expect dialogs 0" \
        "action win.new-folder" "wait 300" "expect dialogs 1" "answer cancel" "wait 300" \
        "action win.new-incus-host" "wait 300" "expect dialogs 1" "action window.close" \
        "wait 400" "expect dialogs 0" "press <Ctrl><Shift>r" "expect disconnected 0" \
        "type printf '\\033]0;local\\007'; cat\\n" "wait 300" "action win.open-session down" \
        "until Connection refused" "wait 300" "expect disconnected 1" "press <Ctrl><Shift>r" \
        "expect disconnected 0" "wait 700" "expect disconnected 1" \
        "expect title mXterm - Nothing there" "action win.next-tab" "expect title mXterm" \
        "action win.next-tab" "expect title mXterm - Nothing there" "action win.previous-tab" \
        "expect title mXterm" "press <Ctrl><Shift>a" "press <Ctrl><Shift>k" "wait 500" \
        "expect tabs 2" quit >"$run" || { cat "$run"; return 1; }
    ! grep '^missing' "$run" || fail "an option does nothing"
    (($(grep -c '^on \|^off ' "$run") >= 34)) || fail "$(<"$run")"
}

scenario_f1_shows_about_once() {
    drive "wait 800" "expect dialogs 0" "press F1" "wait 300" "expect dialogs 1" \
        "press F1" "wait 300" "action window.close" "wait 500" "expect dialogs 0" quit
}

scenario_popups_stack_and_close() {
    drive "wait 800" "action win.new-session" "wait 400" "action win.delete-session down" \
        "wait 400" "action window.close" "wait 400" "expect dialogs 1" "action window.close" \
        "wait 400" "expect dialogs 0" "expect tabs 1" "type echo back-\$((40+2))\\n" \
        "until back-42" quit || return
    # The last shell ending closes neither the window nor what is open in front of it.
    drive "wait 800" "action win.new-session" "wait 400" "type exit\\n" "wait 1000" \
        "expect tabs 0" "expect dialogs 1" "action window.close" "wait 400" "expect dialogs 0" quit
}

scenario_window_stays_without_tabs() {
    local name
    name=$("$app" --version | sed 's/ [0-9.]* ([0-9A-Z-]*)$//')
    # Actions for a terminal do nothing then, and tabs can be opened again.
    drive "wait 800" "type exit\\n" "wait 700" "expect tabs 0" "expect live-panes 0" \
        "expect title $name" "shot ${TEST_SHOT:-$XDG_RUNTIME_DIR/shot}" \
        "action win.zoom-in" "action win.split-right" "action win.copy" "action win.find" \
        "action win.toggle-files" "action win.next-pane" "action win.close-pane" "wait 200" \
        "expect tabs 0" "action win.new-tab" "wait 500" "expect tabs 1" \
        "type echo again-\$((40+2))\\n" "until again-42" "action win.close-pane" "wait 500" \
        "expect tabs 0" "action win.open-session key" "until \$" "expect tabs 1" \
        "type exit\\n" "wait 700" "expect tabs 0" "action window.close" "wait 3000" \
        "expect tabs 99" || fail "the empty window could not be closed"
}

scenario_theme_is_saved() {
    drive "wait 500" "action app.theme dark" "wait 300" quit || return
    grep -q 'theme = "dark"' "$XDG_CONFIG_HOME/$app_id/config.toml" || fail "theme was not saved"
    grep -q 'name = "Test server"' "$XDG_CONFIG_HOME/$app_id/config.toml" || fail "sessions were lost"
}

scenario_saved_password() {
    rm ~/.ssh/known_hosts
    drive "wait 800" "save-password lab $password" "action win.open-session lab" \
        "until fingerprint" "type yes\\n" "until \$" \
        "type echo logged-in-\$((40+2)); env | grep -c MXTERM\\n" "until logged-in-42" \
        "action win.split-right" "until \$" "type echo shared-\$((40+2))\\n" "until shared-42" \
        "type exit 3\\n" "wait 700" "expect panes 1" "type exit\\n" "wait 700" "expect tabs 1" quit ||
        return
    [[ $(grep -c 'Accepted password' "$TEST_SSH_FOLDER/sshd.log") == 1 ]] ||
        fail "the second terminal did not reuse the login"
    ! grep -rqF 'S3cret' "$XDG_CONFIG_HOME" "$XDG_RUNTIME_DIR" --exclude-dir=keyrings \
        --devices=skip || fail "the password is readable on disk"
    sleep 1
    ! compgen -G "$XDG_RUNTIME_DIR/mXterm/*.ssh" >/dev/null || fail "the connection was left open"
}

scenario_wrong_saved_password_is_offered_once() {
    drive "wait 800" "save-password lab wrong" "action win.open-session lab" \
        "until Permission denied" "wait 500" "until 's password:" "type $password\\n" "until \$" \
        "type echo logged-in-\$((40+2))\\n" "until logged-in-42" quit || return
    [[ $(grep -c 'Failed password' "$TEST_SSH_FOLDER/sshd.log") == 1 ]] ||
        fail "the rejected password was sent more than once"
}

scenario_password_is_not_sent_elsewhere() {
    # The session is pointed at another user after the password was saved.
    drive "wait 800" "save-password lab $password" "wait 200" quit || return
    sed -i '0,/user = "tester"/s//user = "someone"/' "$XDG_CONFIG_HOME/$app_id/config.toml"
    drive "wait 800" "action win.open-session lab" "until someone@127.0.0.1's password:" quit ||
        return
    ! grep -q 'Failed password' "$TEST_SSH_FOLDER/sshd.log" || fail "the password was sent"
}

scenario_password_is_not_exposed() {
    drive "wait 800" "save-password lab $password" "action win.open-session lab" "until \$" \
        "type sleep 5\\n" "wait 3000" quit &
    sleep 3
    local process
    for process in /proc/[0-9]*; do
        if tr '\0' '\n' 2>/dev/null <"$process/cmdline" | grep -qF 'S3cret' &&
            ! tr '\0' ' ' <"$process/cmdline" | grep -q 'ui-test\|test-sshd\|grep'; then
            fail "the password is in the arguments of $(<"$process/comm")"
        fi
    done
    for process in $(pgrep -x ssh); do
        ! grep -qaF 'S3cret' "/proc/$process/environ" || fail "the password is in the environment"
    done
    wait $!
}

scenario_lost_keyring_keeps_the_vault() {
    drive "wait 800" "save-password lab $password" "wait 200" quit || return
    local before
    before=$(md5sum "$XDG_CONFIG_HOME/$app_id/vault.bin")
    secret-tool clear purpose vault-key 2>/dev/null || fail 'no key to clear'
    drive "wait 800" "save-password lab other" "action win.open-session lab" \
        "until 's password:" quit >"$XDG_RUNTIME_DIR/output" || return
    grep -q 'password not saved: The key' "$XDG_RUNTIME_DIR/output" ||
        fail "a lost key was not reported: $(<"$XDG_RUNTIME_DIR/output")"
    [[ $(md5sum "$XDG_CONFIG_HOME/$app_id/vault.bin") == "$before" ]] || fail "the vault was changed"
}

scenario_title_names_the_connection() {
    # The app's name may have been changed in app.properties.
    local name
    name=$("$app" --version | sed 's/ [0-9.]* ([0-9A-Z-]*)$//')
    drive "wait 500" "expect title $name" "action win.open-session key" "until \$" \
        "expect title $name - Key login" "shot ${TEST_SHOT:-$XDG_RUNTIME_DIR/shot}" \
        "action win.new-tab" "wait 300" "expect title $name" "action win.close-pane" "wait 500" \
        "expect title $name - Key login" "type exit\\n" "wait 700" "expect title $name" quit
}

scenario_key_login() {
    drive "wait 800" "action win.open-session key" "until \$" "type echo key-\$((40+2))\\n" \
        "until key-42" quit
}

scenario_dropped_connection_and_reconnect() {
    drive "wait 800" "action win.open-session key" "until \$" "type kill -9 \$PPID\\n" \
        "wait 1000" "expect disconnected 1" "expect tabs 2" "reconnect" "wait 1500" \
        "expect disconnected 0" "type echo again-\$((40+2))\\n" "until again-42" quit
}

scenario_file_panel() {
    local data=$XDG_RUNTIME_DIR/data
    mkdir "$data" "$data/back"
    head -c 300000000 /dev/urandom >"$data/large file"
    drive "wait 800" "action win.open-session key" "until \$" "action win.toggle-files" \
        "type mkdir made-remotely\\n" "wait 500" "action win.toggle-files" "action win.toggle-files" \
        "mem before" "upload $data/large file" "until-transferred" "until-listed large file" \
        "download large file $data/back" "wait 50" "until-transferred" "mem after" \
        "shot ${TEST_SHOT:-$XDG_RUNTIME_DIR/shot}" "type exit\\n" "wait 700" "expect tabs 1" \
        "expect live-panes 1" "expect live-file-panels 0" quit >"$XDG_RUNTIME_DIR/output" || { cat "$XDG_RUNTIME_DIR/output"; return 1; }
    grep -E 'mem|transferred' "$XDG_RUNTIME_DIR/output"
    cmp "$data/large file" "$data/back/large file" || fail "the file was damaged"
    local before after
    before=$(sed -n 's/.*before.*private=\([0-9]*\).*/\1/p' "$XDG_RUNTIME_DIR/output")
    after=$(sed -n 's/.*after.*private=\([0-9]*\).*/\1/p' "$XDG_RUNTIME_DIR/output")
    ((after - before < 30000)) || fail "memory grew by $((after - before)) kB"
}

scenario_files_stop_cleanly_when_disconnected() {
    local data=$XDG_RUNTIME_DIR/data
    mkdir "$data"
    head -c 300000000 /dev/zero >"$data/large"
    drive "wait 800" "action win.open-session key" "until \$" "action win.toggle-files" "wait 700" \
        "upload $data/large" "type kill -9 \$PPID\\n" "until-transferred" "wait 500" \
        "expect disconnected 1" "expect files-offline 1" quit
}

scenario_port_forward() {
    local web=$((TEST_SSH_PORT + 20000)) listen=$((TEST_SSH_PORT + 10000))
    (cd /usr/share/empty && exec python3 -m http.server --bind 127.0.0.1 "$web" >/dev/null 2>&1) &
    local server=$!
    cat >>"$XDG_CONFIG_HOME/$app_id/config.toml" <<EOF
[[sessions]]
id = "tunnel"
name = "Tunnel"
host = "testalias"
user = "tester"
key_file = "$TEST_SSH_FOLDER/user_key"
[[sessions.forwards]]
kind = "local"
listen = "127.0.0.1:$listen"
target = "127.0.0.1:$web"
EOF
    drive "wait 800" "action win.open-session tunnel" "until \$" "wait 3000" quit &
    local app=$! status=1
    for _ in {1..40}; do
        sleep 0.1
        curl -sf "http://127.0.0.1:$listen/" | grep -q 'Directory listing' && status=0 && break
    done
    wait $app || status=1
    kill $server
    ((status == 0)) || fail "the tunnel did not carry a web page"
}

scenario_x11_forwarding() {
    if ! command -v xauth >/dev/null || ! command -v xprop >/dev/null; then
        echo "skipped: xauth or xprop is not installed"
        return
    fi
    # A second session with X11 turned on; the first one must not get it.
    sed '/^id = "key"/,/^key_file/!d; s/"key"/"x11"/' "$XDG_CONFIG_HOME/$app_id/config.toml" \
        >"$XDG_RUNTIME_DIR/x11"
    { echo '[[sessions]]'; cat "$XDG_RUNTIME_DIR/x11"; echo 'x11 = true'; } \
        >>"$XDG_CONFIG_HOME/$app_id/config.toml"
    drive "wait 800" "action win.open-session key" "until \$" "type echo display=[\$DISPLAY]\\n" \
        "until display=[]" "action win.open-session x11" "until \$" \
        "type echo x=\${DISPLAY%:*} && xprop -root >/dev/null && echo x11-\$((40+2))\\n" \
        "until x=localhost" "until x11-42" quit
}

scenario_preferences_and_core_limit() {
    sed -i '/^\[settings\]/a theme = "light"\nfont = "Monospace 15"\nscrollback_lines = 500' \
        "$XDG_CONFIG_HOME/$app_id/config.toml"
    drive "wait 800" "type ulimit -c; grep core /proc/\$PPID/limits\\n" "wait 500" text \
        "action win.preferences" "wait 600" "shot ${TEST_SHOT2:-$XDG_RUNTIME_DIR/shot}" quit \
        >"$XDG_RUNTIME_DIR/output" || return
    grep -q 'Max core file size *0 ' "$XDG_RUNTIME_DIR/output" ||
        fail "the app would write core dumps: $(<"$XDG_RUNTIME_DIR/output")"
    [[ $(sed -n 2p "$XDG_RUNTIME_DIR/output") == "$(ulimit -c)" ]] ||
        fail "the shell lost its core limit: $(<"$XDG_RUNTIME_DIR/output")"
}

scenario_app_menu_entry() {
    local icons=$XDG_DATA_HOME/icons/hicolor
    mkdir -p "$icons/scalable/apps"
    touch -d "2 days ago" "$icons"
    drive "wait 500" "action app.app-menu" quit || return
    local entry=$XDG_DATA_HOME/applications/$app_id.desktop
    desktop-file-validate "$entry" || fail "the entry is not valid"
    grep -qF "Exec=\"$app\"" "$entry" || fail "wrong program: $(grep Exec "$entry")"
    cmp resources/icon.svg "$icons/scalable/apps/$(sed -n 's/^Icon=//p' "$entry").svg" ||
        fail "the icon is missing"
    # GNOME does not find the icon otherwise.
    [[ $(find "$icons" -maxdepth 0 -mmin -5) ]] || fail "the icon folder was not refreshed"
    drive "wait 500" "action app.app-menu" quit || return
    [[ -z $(find "$XDG_DATA_HOME" -iname '*mXterm*') ]] || fail "files were left behind"
}

scenario_files_with_connection_sharing_refused() {
    # The panel then logs in by itself: with the saved password if there is one...
    drive "wait 800" "save-password lab $password" "action win.open-session lab" "until \$" \
        "action win.toggle-files" "until-listed .cache" "expect dialogs 0" quit || return
    # ...and by asking in a dialog otherwise.
    sed -i '/^password_saved/d' "$XDG_CONFIG_HOME/$app_id/config.toml"
    drive "wait 800" "action win.open-session lab" "until 's password:" "type $password\\n" \
        "until \$" "action win.toggle-files" "wait 1200" "expect dialogs 1" quit
}

scenario_saved_password_keyboard_interactive() {
    drive "wait 800" "save-password lab $password" "action win.open-session lab" "until \$" \
        "type echo logged-in-\$((40+2))\\n" "until logged-in-42" quit || return
    grep -q 'Accepted keyboard-interactive' "$TEST_SSH_FOLDER/sshd.log" || fail "wrong login method"
}

scenario_closing_the_window_disconnects() {
    drive "wait 800" "action win.open-session key" "until \$" "action win.toggle-files" \
        "until-listed .cache" close-window || return
    sleep 1
    ! pgrep -f "ControlPath=$XDG_RUNTIME_DIR" >/dev/null || fail "ssh is still running"
    [[ $(find "$XDG_RUNTIME_DIR/mXterm" -name '*.ssh' | wc -l) == 0 ]] || fail "a socket was left"
}

scenario_folders_can_be_nested_and_moved() {
    drive "wait 500" "until-sidebar Lab" "move session key Work/Web" "until-sidebar Web" \
        "move folder Lab Work" "move session down Work" \
        "move folder Work Work/Web" "wait 300" "expect dialogs 1" sidebar \
        "shot ${TEST_SHOT:-$XDG_RUNTIME_DIR/shot}" quit >"$XDG_RUNTIME_DIR/output" || return
    diff <(grep -v '^Hostile' "$XDG_RUNTIME_DIR/output") - <<'EOF' || fail "the tree is wrong"
Work
  Lab
    Test server
  Web
    Key login
  Nothing there
EOF
    # Written in the new format, with a copy of the old file next to it.
    grep -q '^version = 3' "$XDG_CONFIG_HOME/$app_id/config.toml" || fail "the format was not raised"
    grep -q '^version = 1' "$XDG_CONFIG_HOME/$app_id/config.toml.v1.bak" || fail "no backup"
    drive "wait 500" sidebar quit | grep -q '^    Key login' || fail "the folders were not saved"
}

scenario_empty_folders_are_removed() {
    printf '%s\n' 'folders = ["Lab", "New"]' | cat - "$XDG_CONFIG_HOME/$app_id/config.toml" >"$XDG_RUNTIME_DIR/config"
    sed -i 's/^version = 1/version = 3/' "$XDG_RUNTIME_DIR/config"
    mv "$XDG_RUNTIME_DIR/config" "$XDG_CONFIG_HOME/$app_id/config.toml"
    drive "wait 500" "until-sidebar New" "move session key Work/Web" "until-sidebar Web" \
        "move session key Lab" "wait 300" "expect dialogs 0" sidebar \
        "action win.delete-session lab" "wait 300" "answer go" "wait 300" \
        "action win.delete-session key" "wait 300" "answer go" "wait 300" sidebar \
        "action win.delete-folder New" "wait 300" "expect dialogs 0" sidebar quit \
        >"$XDG_RUNTIME_DIR/output" || return
    diff <(grep -v '^Hostile' "$XDG_RUNTIME_DIR/output") - <<'EOF' || fail "the tree is wrong"
Lab
  Key login
  Test server
New
Nothing there
New
Nothing there
Nothing there
EOF
}

add_incus_host() { # ID NAME [SESSION]
    printf '[[incus]]\nid = "%s"\nname = "%s"\n' "$1" "$2" >>"$XDG_CONFIG_HOME/$app_id/config.toml"
    [[ -z ${3:-} ]] || echo "session = \"$3\"" >>"$XDG_CONFIG_HOME/$app_id/config.toml"
}

scenario_incus_here() {
    add_incus_host box Box
    local name
    name=$("$app" --version | sed 's/ [0-9.]* ([0-9A-Z-]*)$//')
    drive "wait 500" "action win.refresh-incus-host box" "until-sidebar * | web-1" \
        "until-sidebar - | db" "open-container box db" "wait 300" "expect tabs 1" \
        "expect dialogs 1" "open-container box web-1" "until \$" "expect title $name - web-1" \
        "type echo \$CONTAINER\\n" "until web-1 over []" "action win.split-right" "until \$" \
        "expect panes 2" "type exit\\n" "wait 500" "expect panes 1" "type exit\\n" "wait 500" \
        "expect tabs 1" "open-container box no-bash" "until Command not found" "wait 200" \
        "expect disconnected 1" quit
}

scenario_incus_on_a_server() {
    add_incus_host far Far lab
    local name
    name=$("$app" --version | sed 's/ [0-9.]* ([0-9A-Z-]*)$//')
    drive "wait 800" "save-password lab $password" "action win.refresh-incus-host far" \
        "until-sidebar * | web-1" "expect dialogs 0" "open-container far web-1" "until \$" \
        "expect title $name - web-1 on Test server" "type echo \$CONTAINER\\n" \
        "until web-1 over [ssh]" "shot ${TEST_SHOT:-$XDG_RUNTIME_DIR/shot}" \
        "action win.toggle-files" "expect live-file-panels 0" "type exit\\n" "wait 700" \
        "expect tabs 1" "action win.refresh-incus-host far" "wait 1000" "until-sidebar - | db" \
        close-window || return
    [[ $(grep -c 'Accepted password' "$TEST_SSH_FOLDER/sshd.log") == 1 ]] ||
        fail "the login was not shared"
    sleep 1
    ! pgrep -f "ControlPath=$XDG_RUNTIME_DIR" >/dev/null || fail "ssh is still running"
}

saved_hosts() { # COUNT
    local count
    count=$(grep -c '^\[\[incus\]\]' "$XDG_CONFIG_HOME/$app_id/config.toml")
    ((count == $1)) || fail "$count Incus connections were saved instead of $1"
}

scenario_incus_is_checked_before_saving() {
    local incus
    incus=$(command -v incus)
    # The stand-in is also what the server finds.
    [[ $incus == */home/bin/incus ]] || fail "this is the real Incus: $incus"
    drive "wait 500" "action win.new-incus-host-for down" "wait 300" accept "wait 1000" \
        "shot-popup ${TEST_SHOT:-$XDG_RUNTIME_DIR/shot}" "expect dialogs 1" \
        "action window.close" "wait 300" "expect dialogs 1" "action window.close" "wait 300" \
        "expect dialogs 0" quit || return
    saved_hosts 0
    # Not installed, here and on the server.
    touch "${incus%/*}/containers.missing"
    drive "wait 500" "action win.new-incus-host-in " "wait 300" accept "wait 1000" \
        "action window.close" "wait 300" "expect dialogs 1" "action window.close" "wait 300" \
        "action win.new-incus-host-for key" "wait 300" accept "wait 2000" \
        "action window.close" "wait 300" "expect dialogs 1" quit || return
    saved_hosts 0
    rm "${incus%/*}/containers.missing"
    # Installed, but not for this user.
    touch "${incus%/*}/containers.denied"
    drive "wait 500" "action win.new-incus-host-in " "wait 300" accept "wait 1000" \
        "action window.close" "wait 300" "expect dialogs 1" quit || return
    saved_hosts 0
    rm "${incus%/*}/containers.denied"
    # Cancelled during the check.
    touch "${incus%/*}/containers.slow"
    drive "wait 500" "action win.new-incus-host-in " "wait 300" accept "wait 300" \
        "action window.close" "wait 2000" "expect dialogs 0" quit || return
    saved_hosts 0
    rm "${incus%/*}/containers.slow"
    drive "wait 500" "action win.new-incus-host-in " "wait 300" accept "wait 1000" \
        "expect dialogs 0" "action win.new-incus-host-for key" "wait 300" accept "wait 2000" \
        "expect dialogs 0" quit || return
    saved_hosts 2
}

scenario_incus_containers_can_be_changed() {
    add_incus_host box Box
    drive "wait 500" "action win.refresh-incus-host box" "until-sidebar - | db" \
        "action win.toggle-container box db" "until-sidebar * | db" \
        "action win.toggle-container box db" "until-sidebar - | db" "expect dialogs 0" \
        "action win.toggle-container box no-bash" "wait 500" "expect dialogs 1" \
        "action window.close" "wait 300" "until-sidebar * | no-bash" \
        "action win.delete-container box db" "wait 300" "expect dialogs 1" "answer cancel" \
        "wait 500" "until-sidebar - | db" "expect sidebar-rows 9" \
        "action win.delete-container box db" "wait 300" "answer delete" "wait 500" \
        "expect sidebar-rows 8" "action win.delete-container box web-1" "wait 300" \
        "answer delete" "wait 500" "expect sidebar-rows 7" "expect dialogs 0" quit
}

scenario_incus_containers_change_on_a_server() {
    add_incus_host far Far key
    drive "wait 800" "action win.refresh-incus-host far" "until-sidebar - | db" \
        "action win.toggle-container far db" "until-sidebar * | db" \
        "action win.toggle-container far db" "until-sidebar - | db" \
        "action win.delete-container far db" "wait 300" "answer delete" "wait 1000" \
        "expect sidebar-rows 8" "expect dialogs 0" quit
}

scenario_incus_several_containers_can_be_changed() {
    add_incus_host box Box
    local folder
    folder=$(dirname "$(command -v incus)")
    # Stopping no-bash fails, which must not keep web-1 from being stopped.
    drive "wait 500" "action win.refresh-incus-host box" "until-sidebar - | db" \
        "select-row - | db" "select-row * | no-bash" "select-row * | web-1" \
        "action win.stop-containers box db" "until-sidebar - | web-1" "wait 500" \
        "expect dialogs 1" "action window.close" "wait 300" "until-sidebar * | no-bash" \
        "action win.start-containers box db" "until-sidebar * | db" "until-sidebar * | web-1" \
        "wait 300" "expect dialogs 0" "action win.toggle-container box web-1" \
        "until-sidebar - | db" "until-sidebar - | web-1" "wait 500" "expect dialogs 1" \
        "action window.close" "wait 300" quit || return
    diff <(grep -v '^list' "$folder/containers.log") - <<'EOF' || fail "wrong commands"
stop --quiet --timeout 60 no-bash
stop --quiet --timeout 60 web-1
start --quiet db
start --quiet web-1
stop --quiet --timeout 60 db
stop --quiet --timeout 60 no-bash
stop --quiet --timeout 60 web-1
EOF
    # The 1st, 3rd and 5th begin a new selection; the others follow a second later.
    awk '$1 == "start" { n++; if (open || (n ~ /^[2467]$/ && $2 - last < 1e9)) bad = 1; open = 1 }
         $1 == "end" { open = 0; last = $2 }
         END { exit bad || n != 7 }' "$folder/containers.times" ||
        fail "the commands were not a second apart: $(<"$folder/containers.times")"
}

scenario_incus_several_containers_can_be_deleted() {
    add_incus_host far Far key
    drive "wait 800" "action win.refresh-incus-host far" "until-sidebar - | db" \
        "select-row - | db" "select-row * | web-1" "action win.delete-container far db" \
        "wait 300" "expect dialogs 1" "shot ${TEST_SHOT:-$XDG_RUNTIME_DIR/shot}" "answer cancel" \
        "wait 500" "expect sidebar-rows 9" "action win.delete-container far db" "wait 300" \
        "answer delete" "wait 3500" "expect sidebar-rows 7" "until-sidebar * | no-bash" \
        "expect dialogs 0" quit
}

scenario_incus_closing_the_window_cancels_the_rest() {
    add_incus_host box Box
    local log
    log=$(dirname "$(command -v incus)")/containers.log
    drive "wait 500" "action win.refresh-incus-host box" "until-sidebar - | db" \
        "select-row - | db" "select-row * | web-1" "action win.delete-container box db" \
        "wait 300" "answer delete" "wait 200" "action window.close" "wait 200" \
        "expect dialogs 1" "answer go" "wait 5000" || return
    sleep 1.5
    grep -q '^delete --quiet db' "$log" || fail "nothing was deleted"
    ! grep -q 'web-1' "$log" || fail "the rest was not cancelled"
}

scenario_incus_groups_can_be_started_and_stopped() {
    add_incus_host box Box
    local folder
    folder=$(dirname "$(command -v incus)")
    # Only what is in the group, whatever is selected, and also while it is closed.
    drive "wait 500" "action win.refresh-incus-host box" "until-sidebar - | db" \
        "action win.move-to-group box db My web" "action win.move-to-group box web-1 My web" \
        "select-row * | no-bash" "group-menu box My web" "action win.start-group box My web" "until-sidebar * | db" \
        "wait 300" "action win.stop-group box My web" "until-sidebar - | db" \
        "until-sidebar - | web-1" "until-sidebar * | no-bash" "wait 300" \
        "action win.start-group box Missing" "toggle-group box My web" "wait 300" \
        "expect sidebar-rows 8" "action win.start-group box My web" "wait 2500" "toggle-group box My web" \
        "until-sidebar * | db" "until-sidebar * | web-1" "expect dialogs 0" quit >"$XDG_RUNTIME_DIR/output" || return
    grep -qxF 'Start All (1) | Stop All (1) | Rename… | Remove Group…' "$XDG_RUNTIME_DIR/output" ||
        fail "the menu is wrong: $(<"$XDG_RUNTIME_DIR/output")"
    diff <(grep -v '^list' "$folder/containers.log") - <<'EOF' || fail "wrong commands"
start --quiet db
stop --quiet --timeout 60 db
stop --quiet --timeout 60 web-1
start --quiet db
start --quiet web-1
EOF
    awk '$1 == "start" { n++; if (open || (n ~ /^[35]$/ && $2 - last < 1e9)) bad = 1; open = 1 }
         $1 == "end" { open = 0; last = $2 }
         END { exit bad || n != 5 }' "$folder/containers.times" ||
        fail "the commands were not a second apart: $(<"$folder/containers.times")"
}

scenario_incus_containers_can_be_grouped() {
    add_incus_host box Box
    local log
    log=$(dirname "$(command -v incus)")/containers.log
    drive "wait 500" "action win.refresh-incus-host box" "until-sidebar - | db" \
        "select-row - | db" "select-row * | web-1" \
        "action win.move-to-group box db My web" "until-sidebar My web" \
        "action win.new-group box no-bash" "wait 300" "expect dialogs 1" \
        "action window.close" "wait 300" "action win.move-to-group box no-bash Other" sidebar \
        "shot ${TEST_SHOT:-$XDG_RUNTIME_DIR/shot}" quit >"$XDG_RUNTIME_DIR/output" || return
    diff <(sed -n '/^Box/,$p' "$XDG_RUNTIME_DIR/output") - <<'EOF' || fail "the groups are wrong"
Box
  My web
    - | db
    * | web-1
  Other
    * | no-bash
EOF
    [[ $(sort -u "$log") == 'list --format csv -c ns' ]] || fail "Incus was told: $(<"$log")"
    # They are still there next time, and removing one leaves the containers alone.
    drive "wait 500" "action win.refresh-incus-host box" "until-sidebar My web" \
        "action win.move-to-group box web-1 " "action win.remove-group box Other" "wait 300" \
        "answer go" "wait 300" sidebar "action win.delete-container box db" "wait 300" \
        "answer delete" "wait 800" quit >"$XDG_RUNTIME_DIR/output" || return
    diff <(sed -n '/^Box/,$p' "$XDG_RUNTIME_DIR/output") - <<'EOF' || fail "the groups are wrong"
Box
  My web
    - | db
  * | no-bash
  * | web-1
EOF
    grep -q '"db"' "$XDG_CONFIG_HOME/$app_id/config.toml" && fail "a deleted container is grouped"
    return 0
}

scenario_incus_groups_without_containers_are_removed() {
    add_incus_host box Box
    local list
    list=$(dirname "$(command -v incus)")/containers
    drive "wait 500" "action win.refresh-incus-host box" "until-sidebar - | db" \
        "action win.move-to-group box db Data" "action win.move-to-group box web-1 Web" \
        "until-sidebar Web" "wait 300" quit || return
    # Deleted by someone else.
    sed -i '/^db,/d' "$list"
    drive "wait 500" "action win.refresh-incus-host box" "until-sidebar Web" "wait 300" \
        "expect dialogs 0" sidebar "action win.move-to-group box web-1 " "wait 300" \
        "expect dialogs 0" sidebar quit >"$XDG_RUNTIME_DIR/output" || return
    diff <(grep -A4 '^Box' "$XDG_RUNTIME_DIR/output" | grep '^  ') - <<'END' || fail "the groups are wrong"
  Web
    * | web-1
  * | no-bash
  * | no-bash
  * | web-1
END
}

scenario_incus_problems_are_shown() {
    add_incus_host dead Dead down
    add_incus_host lost Lost gone
    drive "wait 500" "action win.refresh-incus-host dead" "wait 1500" \
        "action win.refresh-incus-host lost" "wait 300" sidebar \
        "shot ${TEST_SHOT:-$XDG_RUNTIME_DIR/shot}" "action win.delete-session down" "wait 300" \
        "expect dialogs 1" "expect sidebar-rows 9" quit >"$XDG_RUNTIME_DIR/output" || return
    grep -q 'Connection refused' "$XDG_RUNTIME_DIR/output" || fail "$(<"$XDG_RUNTIME_DIR/output")"
    grep -q 'no longer exists' "$XDG_RUNTIME_DIR/output" || fail "$(<"$XDG_RUNTIME_DIR/output")"
}

scenario_failures_are_shown() {
    drive "wait 800" "action win.open-session down" "until Connection refused" "wait 300" \
        "expect disconnected 1" "action win.open-session bad" "until host is not valid" quit || return
    [[ ! -e $XDG_RUNTIME_DIR/hostile ]] || fail "a hostile host name ran a command"
}

if [[ ${1:-} == --one ]]; then
    setup
    "scenario_$2"
    exit
fi

mapfile -t scenarios < <(declare -F | sed -n 's/^declare -f scenario_//p')
(($# == 0)) || scenarios=("$@")
results=$(mktemp -d)
# In a full build, all details go into its log, also those of tests that passed.
finish() {
    local file
    if [[ -n ${BUILD_APP_LOG:-} ]]; then
        for file in "$results"/*.log "$results"/*.stderr; do
            [[ ! -s $file ]] || { printf '\n-- Details: %s --\n' "${file##*/}"; cat "$file"; }
        done >>"$BUILD_APP_LOG"
    fi
    rm -rf "$results"
}
trap finish EXIT
port=$((20000 + RANDOM % 10000))

# Each scenario has its own server, display and settings, so they run in parallel.
one() {
    local name=$1 port=$2 folder=$results/$1.server
    mkdir "$folder"
    case $name in
        *_sharing_refused) export TEST_MAX_SESSIONS=1 ;;
        *incus*)
            # The server has its own /home.
            mkdir "$folder/home"
            # Without the copy, the real Incus would be found.
            cp -r scripts/fake-incus "$folder/home/bin" && [[ -x $folder/home/bin/incus ]] ||
                { touch "$results/failed"; echo "FAILED  $name (no stand-in for Incus)"; return; }
            # The server's user, who is someone else, changes the list of containers.
            chmod 777 "$folder/home/bin"
            export TEST_PATH=/home/tester/bin:/usr/bin PATH=$folder/home/bin:$PATH
            ;;
        *_keyboard_interactive) export TEST_PASSWORD_AUTH=no TEST_KBD_AUTH=yes ;;
    esac
    if scripts/test-sshd.sh "$folder" "$port" "$password" \
        scripts/headless.sh "$PWD/scripts/ui-test.sh" "$app" --one "$name" \
        >"$results/$name.log" 2>"$results/$name.stderr"; then
        echo "ok      $name"
        grep '^skipped' "$results/$name.log" | sed 's/^/        /'
        [[ -z ${VERBOSE:-} ]] || cat "$results/$name.log"
    else
        touch "$results/failed"
        echo "FAILED  $name"
        grep -v '^until .* ms' "$results/$name.log" | sed 's/^/        /'
    fi
}
for name in "${scenarios[@]}"; do
    while (($(jobs -rp | wc -l) >= 4)); do wait -n; done
    port=$((port + 1))
    one "$name" "$port" &
done
wait
[[ ! -e $results/failed ]]
