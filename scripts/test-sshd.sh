#!/usr/bin/env bash
# A throwaway SSH server for tests, with its own user "tester" and password.
#   scripts/test-sshd.sh FOLDER PORT PASSWORD [COMMAND...]
# Keys, logs and the user's home are kept in FOLDER. Runs COMMAND once the
# server is up and stops the server afterwards. It lives in private namespaces,
# so no system account, file or service is involved.
set -euo pipefail

if [[ $1 != --inside ]]; then
    folder=$(realpath "$1") port=$2 password=$3
    shift 3
    mkdir -p "$folder/home"
    [[ -f $folder/host_key ]] || ssh-keygen -qt ed25519 -N '' -f "$folder/host_key"
    [[ -f $folder/user_key ]] || ssh-keygen -qt ed25519 -N '' -f "$folder/user_key"
    cat >"$folder/sshd_config" <<EOF
Port $port
ListenAddress 127.0.0.1
HostKey $folder/host_key
AuthorizedKeysFile /etc/ssh/tester_keys
StrictModes no
UsePAM yes
PasswordAuthentication ${TEST_PASSWORD_AUTH:-yes}
KbdInteractiveAuthentication ${TEST_KBD_AUTH:-no}
X11Forwarding yes
X11UseLocalhost yes
MaxSessions ${TEST_MAX_SESSIONS:-20}
Subsystem sftp internal-sftp
PidFile none
${TEST_PATH:+SetEnv PATH=$TEST_PATH}
EOF
    hash=$(openssl passwd -6 -stdin <<<"$password")
    unshare --map-auto --map-root-user --mount --pid --fork --kill-child \
        "$0" --inside "$folder" "$hash" >"$folder/sshd.log" 2>&1 &
    server=$!
    # `unshare` ignores a polite signal; its child dies together with it.
    trap 'kill -KILL $server 2>/dev/null || true; wait $server 2>/dev/null || true
        unshare --map-auto --map-root-user rm -rf "$folder/home" "$folder/work"' EXIT
    for _ in {1..100}; do
        (: </dev/tcp/127.0.0.1/"$port") 2>/dev/null && break
        kill -0 $server 2>/dev/null || { cat "$folder/sshd.log" >&2; exit 1; }
        sleep 0.05
    done
    export TEST_SSH_FOLDER=$folder TEST_SSH_PORT=$port
    "$@"
    exit
fi

folder=$2 hash=$3
mount -t proc proc /proc
mount -t devpts -o newinstance,ptmxmode=0666,mode=0620,gid=5 devpts /dev/pts
mount --bind /dev/pts/ptmx /dev/ptmx
chmod 755 "$folder/home"
chown 1000:1000 "$folder/home"
work=$folder/work
mkdir -p "$work"
mount -t tmpfs -o mode=755 tmpfs "$work"
cp "$folder/user_key.pub" "$work/tester_keys"
cp "$folder/host_key" "$folder/sshd_config" "$work/"
chmod 600 "$work/host_key"
mkdir "$work/empty" "$work/ssh" "$work/run"
cp -r /etc/ssh/ssh_config* "$work/ssh/" 2>/dev/null || true
mv "$work/tester_keys" "$work/ssh/"
{ grep -v '^tester:' /etc/passwd; echo 'tester:x:1000:1000::/home/tester:/bin/bash'; } >"$work/passwd"
{ echo "tester:$hash:20000:0:99999:7:::"; echo 'sshd:!!:20000::::::'; } >"$work/shadow"
chmod 600 "$work/shadow"
printf '%s\n' 'auth required pam_unix.so' 'account required pam_unix.so' \
    'session required pam_permit.so' >"$work/pam"
mount -t tmpfs tmpfs /home
mkdir /home/tester
mount --bind "$folder/home" /home/tester
mount --bind "$work/passwd" /etc/passwd
mount --bind "$work/shadow" /etc/shadow
mount --bind "$work/pam" /etc/pam.d/sshd
mount --bind "$work/ssh" /etc/ssh
mount --bind "$work/empty" /usr/share/empty.sshd
mount --bind "$work/run" /run/user 2>/dev/null || true
sed -i "s#^HostKey .*#HostKey $work/host_key#" "$work/sshd_config"
exec /usr/sbin/sshd -D -e -f "$work/sshd_config"
