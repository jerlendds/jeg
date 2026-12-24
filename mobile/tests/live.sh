#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
./deps.sh
bash tests/test-deps.sh
bin="$PWD/../zed/target/debug"
dir=$(mktemp -d)
export JEG_CORE_HOME="$dir"
unset JEG_TERMINAL
port=$(python3 -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')
for file in host client; do
    ssh-keygen -q -t ecdsa -b 256 -N '' -f "$dir/$file"
done
cat > "$dir/config" <<CONFIG
ListenAddress 127.0.0.1
Port $port
HostKey $dir/host
PidFile $dir/pid
AuthorizedKeysFile $dir/client.pub
PasswordAuthentication no
KbdInteractiveAuthentication no
AllowTcpForwarding no
AllowStreamLocalForwarding local
StrictModes no
SetEnv JEG_CORE_HOME=$dir
Subsystem sftp internal-sftp
CONFIG
/usr/sbin/sshd -D -e -f "$dir/config" &
server=$!
"$bin/jegd" &
service=$!
trap 'kill "$server" "$service" || true; rm -rf "$dir"' EXIT
printf hello > "$dir/sample.js"
javac --release 17 -cp target/jsch.jar:target/json.jar -d "$dir" java/Direct.java java/Remote.java java/Jegd.java java/Problems.java tests/Live.java
id=$("$bin/ja" run --cwd "$dir" -- /bin/sh -c 'while read -r line; do stty size; done')
java -ea -cp "$dir:target/jsch.jar:target/json.jar" dev.jeg.mobile.Live "$dir" "$(ssh-keygen -lf "$dir/host.pub"|cut -d' ' -f2)" "$id" "$port"
