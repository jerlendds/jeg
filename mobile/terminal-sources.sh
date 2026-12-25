#!/usr/bin/env bash
# Expand only the pinned terminal libraries. Jeg supplies the session that
# connects the emulator to either a remote service or an Android PTY.
set -euo pipefail
cd "$(dirname "$0")"
root=termux-app-5b657c6adf4304e5198951ce815fe0205dcac29c
tar -xzf target/termux-0.118.3.tar.gz --strip-components=1 -C "${1:?expected staging directory}" \
    --exclude=TerminalSession.java --exclude=ByteQueue.java \
    "$root/terminal-emulator/src/main/java" "$root/terminal-emulator/src/main/jni" \
    "$root/terminal-view/src/main/java" "$root/terminal-view/src/main/res" "$root/LICENSE.md"
patch --batch --fuzz=0 -d "$1" -p1 < terminal-spacing.patch
patch --batch --fuzz=0 -d "$1" -p1 < terminal-input.patch
