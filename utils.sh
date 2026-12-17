#!/usr/bin/env bash

JEG_ROOT=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
ZED_DIR="$JEG_ROOT/zed"
PATCH_STATE="$ZED_DIR/.git/jeg-repair"
PREPARED_STATE="$ZED_DIR/.git/jeg-prepared"

die() {
  printf 'Jeg: %s\n' "$*" >&2
  exit 1
}

lock_checkout() {
  mkdir -- "$JEG_ROOT/.jeg-lock" 2>/dev/null ||
    die "checkout is locked by another command (.jeg-lock)"
  trap 'rmdir -- "$JEG_ROOT/.jeg-lock"' EXIT
  trap 'exit 130' INT
  trap 'exit 143' TERM
}

zed_git() {
  git -C "$ZED_DIR" "$@"
}

read_pin() {
  local pin="$JEG_ROOT/upstream/stable.json"
  ZED_TAG=$(jq -er '.tag | strings | select(test("^v[0-9]+\\.[0-9]+\\.[0-9]+$"))' "$pin") &&
    ZED_COMMIT=$(jq -er '.commit | strings | select(test("^[0-9a-f]{40}$"))' "$pin") ||
    die "invalid tag or commit in upstream/stable.json"
}

require_checkout() {
  local top
  [[ -d "$ZED_DIR/.git" && ! -L "$ZED_DIR" && ! -L "$ZED_DIR/.git" ]] ||
    die "expected a standalone checkout at $ZED_DIR"
  top=$(zed_git rev-parse --show-toplevel)
  [[ "$top" -ef "$ZED_DIR" ]] || die "unexpected Zed checkout root: $top"
}

require_clean_checkout() {
  [[ ! -e "$PATCH_STATE" ]] || die "repair in progress; see dev/update_patches.sh"
  local status
  status=$(zed_git status --porcelain --untracked-files=all)
  [[ -z "$status" ]] || die "Zed checkout has uncommitted changes; preserve or remove them before retrying"
}

apply_patch() {
  zed_git apply --ignore-whitespace "$1"
}

checkpoint() {
  zed_git add -A
  if ! zed_git diff --cached --quiet; then
    zed_git -c user.name=Jeg -c user.email=jeg@localhost \
      commit --quiet --no-gpg-sign -m "$1"
  fi
}

require_no_rejects() {
  local rejects
  rejects=$(zed_git ls-files --cached --others --exclude-standard -- '*.rej')
  [[ -z "$rejects" ]] || die "resolve and remove rejected hunks first: $rejects"
}
