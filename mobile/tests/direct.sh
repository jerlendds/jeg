#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
./deps.sh
bash tests/test-deps.sh
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
export JEG_CORE_HOME="$dir/core" SHELL=/bin/sh
unset JEG_TERMINAL
cargo build --locked --lib
classpath="target/json.jar:target/zxing.jar:target/jsch.jar"
javac --release 17 -cp "$classpath" -d "$dir" java/{Remote,Direct,AgentTranscript,ModProject,ThemeFiles,RemoteThemes,Problems,Jegd}.java tests/DirectLive.java
if [[ ${JEG_TEST_CODEX:-0} == 1 ]]; then
    export CODEX_HOME="$dir/codex" JEG_CODEX_PROXY=1
    mkdir "$CODEX_HOME"
    python3 tests/agent-model.py "$CODEX_HOME" &
    model=$!
    trap 'kill "$model" 2>/dev/null || true; rm -rf "$dir"' EXIT
    for n in {1..100}; do [[ -s "$CODEX_HOME/config.toml" ]] && break; sleep 0.05; done
    test -s "$CODEX_HOME/config.toml"
    HOME="$dir" codex app-server --listen unix:// >"$dir/app.log" 2>&1 &
    server=$!
    trap 'kill "$server" "$model" 2>/dev/null || true; wait "$server" "$model" || true; rm -rf "$dir"' EXIT
    for n in {1..100}; do [[ -S "$CODEX_HOME/app-server-control/app-server-control.sock" ]] && break; sleep 0.05; done
    test -S "$CODEX_HOME/app-server-control/app-server-control.sock" || { cat "$dir/app.log"; exit 1; }
else
    export JEG_CODEX="$PWD/tests/agent-fixture.py" JEG_CODEX_PROXY=0
fi
java -ea -Djava.library.path="${CARGO_TARGET_DIR:-$PWD/target}/debug" -cp "$dir:$classpath" dev.jeg.mobile.DirectLive "${1:-$PWD/../zed/target/debug}"
