#!/usr/bin/env bash
set -euo pipefail
source "$(dirname -- "${BASH_SOURCE[0]}")/utils.sh"

select_patches() {
  local LC_ALL=C
  local had_nullglob=false
  shopt -q nullglob && had_nullglob=true
  shopt -s nullglob
  PATCHES=("$JEG_ROOT"/patches/*.patch "$JEG_ROOT"/patches/"$PLATFORM"/*.patch)
  "$had_nullglob" || shopt -u nullglob
}

select_platform() {
  PLATFORM=${JEG_PLATFORM:-$(uname -s)}
  case "$PLATFORM" in
    Linux|linux) PLATFORM=linux ;;
    Darwin|macos) PLATFORM=macos ;;
    MINGW*|MSYS*|CYGWIN*|windows) PLATFORM=windows ;;
    *) die "unknown patch platform: $PLATFORM" ;;
  esac
}

patch_index() {
  local index
  for index in "${!PATCHES[@]}"; do
    if [[ "${PATCHES[$index]#"$JEG_ROOT/patches/"}" == "$1" ]]; then
      PATCH_INDEX=$index
      return
    fi
  done
  die "patch not found in the $PLATFORM stack: $1"
}

apply_stack() {
  local start=$1 mode=$2 target=${3:-}
  local index patch name
  for ((index = start; index < ${#PATCHES[@]}; index++)); do
    patch=${PATCHES[$index]}
    name=${patch#"$JEG_ROOT/patches/"}
    printf 'Applying %s\n' "$name"
    if [[ "$name" != "$target" ]] && apply_patch "$patch"; then
      checkpoint "Jeg: $name"
      continue
    fi
    [[ "$mode" == repair ]] || die "patch failed: $name (to repair, run ./dev/build.sh)"

    printf '%s\n' "$ZED_COMMIT" "$PLATFORM" "$(zed_git rev-parse HEAD)" "$name" > "$PATCH_STATE"
    if [[ "$name" == "$target" ]] && apply_patch "$patch"; then
      printf 'Editing %s in zed/; save with ./dev/update_patches.sh\n' "$name"
      return
    fi
    zed_git apply --ignore-whitespace --reject "$patch" || true
    die "paused at $name; edit zed/, resolve and remove any .rej files, then run ./dev/update_patches.sh"
  done
  printf '%s\n' "$ZED_COMMIT" "$PLATFORM" "$(zed_git rev-parse HEAD)" > "$PREPARED_STATE"
}

prepare_zed() {
  local mode=$1 target=${2:-}
  require_checkout
  require_clean_checkout
  read_pin
  [[ "$(zed_git rev-parse HEAD)" == "$ZED_COMMIT" ]] ||
    die "expected the pinned upstream HEAD; run ./get-repo.sh first"
  select_platform
  select_patches
  if [[ -n "$target" ]]; then
    patch_index "$target"
  fi

  if [[ -d "$JEG_ROOT/overlay" ]]; then
    cp -a "$JEG_ROOT/overlay/." "$ZED_DIR/"
    checkpoint "Jeg: source overlay"
  fi
  apply_stack 0 "$mode" "$target"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  [[ $# == 0 ]] || die "usage: prepare-zed.sh"
  lock_checkout
  prepare_zed strict
fi
