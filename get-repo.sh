#!/usr/bin/env bash
set -euo pipefail
source "$(dirname -- "${BASH_SOURCE[0]}")/utils.sh"

get_repo() {
  local origin=https://github.com/zed-industries/zed.git
  local api=https://api.github.com/repos/zed-industries/zed/git
  local ref ref_type ref_sha
  read_pin

  ref=$(github_api "$api/ref/tags/$ZED_TAG")
  ref_type=$(jq -er '.object.type' <<< "$ref")
  ref_sha=$(jq -er '.object.sha | strings | select(test("^[0-9a-f]{40}$"))' <<< "$ref")
  while [[ "$ref_type" == tag ]]; do
    ref=$(github_api "$api/tags/$ref_sha")
    ref_type=$(jq -er '.object.type' <<< "$ref")
    ref_sha=$(jq -er '.object.sha | strings | select(test("^[0-9a-f]{40}$"))' <<< "$ref")
  done
  [[ "$ref_type" == commit && "$ref_sha" == "$ZED_COMMIT" ]] ||
    die "GitHub tag $ZED_TAG does not resolve to the pinned commit $ZED_COMMIT"

  if [[ ! -e "$ZED_DIR" && ! -L "$ZED_DIR" ]]; then
    git init --quiet "$ZED_DIR"
    zed_git config core.autocrlf false
    zed_git remote add origin "$origin"
  fi
  require_checkout
  [[ "$(zed_git config --get remote.origin.url)" == "$origin" ]] ||
    die "unexpected origin in $ZED_DIR"
  if zed_git rev-parse --verify --quiet HEAD >/dev/null && zed_git symbolic-ref -q HEAD >/dev/null; then
    die "Zed checkout is on a branch; expected detached HEAD"
  fi
  require_clean_checkout

  zed_git fetch --no-tags --depth 1 origin "$ZED_COMMIT"
  [[ "$(zed_git rev-parse FETCH_HEAD)" == "$ZED_COMMIT" ]] ||
    die "fetched commit did not match $ZED_COMMIT"
  zed_git checkout --detach FETCH_HEAD
  printf 'ZED_TAG=%s\nZED_COMMIT=%s\nRELEASE_VERSION=%s\n' "$ZED_TAG" "$ZED_COMMIT" "${ZED_TAG#v}"
  if [[ -n "${GITHUB_ENV:-}" ]]; then
    printf 'ZED_TAG=%s\nZED_COMMIT=%s\nRELEASE_VERSION=%s\n' \
      "$ZED_TAG" "$ZED_COMMIT" "${ZED_TAG#v}" >> "$GITHUB_ENV"
  fi
}

github_api() {
  local -a headers=(-H 'Accept: application/vnd.github+json')
  if [[ -n "${GH_TOKEN:-${GITHUB_TOKEN:-}}" ]]; then
    headers+=(-H "Authorization: Bearer ${GH_TOKEN:-${GITHUB_TOKEN:-}}")
  fi
  curl --fail --silent --show-error --retry 2 "${headers[@]}" "$1"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  [[ $# == 0 ]] || die "usage: get-repo.sh"
  lock_checkout
  get_repo
fi
