#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
bash tests/test-deps.sh
cargo build --locked --lib
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
javac --release 17 -encoding UTF-8 -cp target/json.jar -d "$dir" java/ThemeFiles.java tests/Themes.java
java -ea -Djava.library.path="${CARGO_TARGET_DIR:-$PWD/target}/debug" \
    -cp "$dir:target/json.jar" dev.jeg.mobile.Themes "$dir/home"
