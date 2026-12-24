#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
./deps.sh
bash tests/test-deps.sh
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
export JEG_CORE_HOME="$dir/core" SHELL=/bin/sh
unset JEG_TERMINAL
classpath="target/json.jar:target/zxing.jar"
javac --release 17 -cp "$classpath" -d "$dir" java/{Remote,Direct}.java tests/DirectLive.java
java -ea -cp "$dir:$classpath" dev.jeg.mobile.DirectLive "${1:-$PWD/../zed/target/debug}"
