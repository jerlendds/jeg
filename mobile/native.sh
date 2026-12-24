#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
./prepare.sh
bin="${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME}/toolchains/llvm/prebuilt/linux-x86_64/bin"
export BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android="--sysroot=$bin/../sysroot --target=aarch64-linux-android26"
export CC_aarch64_linux_android="$bin/aarch64-linux-android26-clang"
export CXX_aarch64_linux_android="$bin/aarch64-linux-android26-clang++"
export AR_aarch64_linux_android="$bin/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64_linux_android"
cargo rustc --locked --target aarch64-linux-android -j 6 --lib -- -C link-arg=-Wl,-z,max-page-size=16384
