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
cargo build --locked "${targets[@]}" "$@"
