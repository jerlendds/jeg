#!/usr/bin/env bash
set -euo pipefail
source "$(dirname -- "${BASH_SOURCE[0]}")/../prepare-zed.sh"

[[ $# == 0 ]] || die "usage: dev/update_patches.sh"
lock_checkout
require_checkout
[[ -f "$PATCH_STATE" ]] || die "no patch repair in progress"
{
  read -r base
  read -r PLATFORM
  read -r head
  read -r name
} < "$PATCH_STATE"
read_pin
[[ "$ZED_COMMIT" == "$base" && "$(zed_git rev-parse HEAD)" == "$head" ]] ||
  die "the pin or checkout HEAD changed during patch repair"
select_patches
patch_index "$name"
require_no_rejects

patch=${PATCHES[$PATCH_INDEX]}
temp_patch=$(mktemp "${patch}.XXXXXX")
trap 'rm -f -- "$temp_patch"; rmdir -- "$JEG_ROOT/.jeg-lock"' EXIT
zed_git add -A
zed_git diff --cached --binary --full-index --no-ext-diff --no-textconv HEAD > "$temp_patch"
[[ -s "$temp_patch" ]] || die "no changes to record for $name"
chmod 644 "$temp_patch"
mv -- "$temp_patch" "$patch"
checkpoint "Jeg: $name"
rm -- "$PATCH_STATE"
printf 'Regenerated %s\n' "$name"
apply_stack "$((PATCH_INDEX + 1))" repair
