#!/usr/bin/env bash
set -euo pipefail
source "$(dirname -- "${BASH_SOURCE[0]}")/../get-repo.sh"
source "$JEG_ROOT/prepare-zed.sh"

[[ $# == 1 ]] || die "usage: dev/patch.sh [platform/]name.patch"
target=${1#patches/}
lock_checkout
select_platform
select_patches
patch_index "$target"
get_repo
prepare_zed repair "$target"
