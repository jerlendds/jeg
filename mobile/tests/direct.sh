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
javac --release 17 -cp "$classpath" -d "$dir" java/{Remote,Direct,ThemeFiles,RemoteThemes,Problems,Jegd}.java tests/DirectLive.java
java -ea -Djava.library.path="${CARGO_TARGET_DIR:-$PWD/target}/debug" -cp "$dir:$classpath" dev.jeg.mobile.DirectLive "${1:-$PWD/../zed/target/debug}"
