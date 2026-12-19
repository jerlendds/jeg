#!/usr/bin/env bash
set -euo pipefail
source "$(dirname -- "${BASH_SOURCE[0]}")/../get-repo.sh"
source "$JEG_ROOT/prepare-zed.sh"

usage() {
  printf 'Usage: dev/build.sh [--strict|--prepared] [--] [cargo build options]\n'
}

mode=repair
case "${1:-}" in
  --strict) mode=strict; shift ;;
  --prepared) mode=prepared; shift ;;
  -h|--help) usage; exit 0 ;;
esac
if [[ "${1:-}" == -- ]]; then
  shift
fi

lock_checkout
if [[ "$mode" == prepared ]]; then
  require_checkout
  require_no_rejects
  read_pin
  state=$PREPARED_STATE
  if [[ -f "$PATCH_STATE" ]]; then
    state=$PATCH_STATE
  fi
  [[ -f "$state" ]] || die "no prepared checkout"
  {
    read -r base
    read -r _platform
    read -r head
  } < "$state"
  [[ "$base" == "$ZED_COMMIT" && "$head" == "$(zed_git rev-parse HEAD)" ]] ||
    die "prepared checkout no longer matches its recorded commit"
else
  get_repo
  prepare_zed "$mode"
fi

cd -- "$ZED_DIR"
targets=(--package zed --bin zed)
if [[ $(uname -s) == Linux && -f crates/jeg_core/Cargo.toml ]]; then
  targets+=(--package jeg_core --bin jegd --bin ja)
fi
# Let Cargo locate the editor even with --profile, --target or --target-dir.
# Preserve explicitly requested machine-readable build output.
for arg in "$@"; do
  case "$arg" in
    --message-format|--message-format=*) cargo build --locked "${targets[@]}" "$@"; exit ;;
  esac
done
editor=$(cargo build --locked "${targets[@]}" "$@" --message-format=json-render-diagnostics |
  jq -r 'select(.reason == "compiler-artifact" and .target.name == "zed" and .executable != null) | .executable')
[[ -n "$editor" ]] || die "Cargo did not report the editor executable"
case "$editor" in
  *.exe)
    editor=${editor//\\//}
    launcher="${editor%/*}/jeg.exe"
    # MSYS symlinks can be copies. Refresh the copy on each build.
    copy=$(mktemp "${editor%/*}/.jeg.XXXXXX")
    cp -p -- "$editor" "$copy"
    mv -f -- "$copy" "$launcher"
    ;;
  *)
    launcher="${editor%/*}/jeg"
    if [[ ! -L "$launcher" || $(readlink "$launcher") != zed ]]; then
      [[ ! -e "$launcher" && ! -L "$launcher" ]] || die "refusing to overwrite $launcher"
      ln -s zed "$launcher"
    fi
    ;;
esac
printf 'Jeg editor: %s\n' "$launcher"
