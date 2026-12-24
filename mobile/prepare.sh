#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
revision=a6d4262a4d2b5cb75faf609b9e325e4df08f78c4
if [[ ! -e upstream ]]; then
    stage=$(mktemp -d ./upstream.XXXXXX)
    git init -q "$stage"
    git -C "$stage" fetch --depth 1 https://github.com/itsbalamurali/gpui-mobile "$revision"
    git -C "$stage" checkout -q --detach "$revision"
    mv -T "$stage" upstream
fi
cd upstream
[[ -d .git && $(git rev-parse HEAD) == "$revision" ]] || {
    echo "Move the existing mobile/upstream checkout aside first." >&2
    exit 1
}
# Compare the complete expected tree without resetting any local repairs.
index=$(mktemp -d)
trap 'rm -f "$index/index"; rmdir "$index"' EXIT
export GIT_INDEX_FILE="$index/index"
git read-tree HEAD
git apply --cached ../patches/*.patch
if git diff --quiet HEAD; then
    git apply ../patches/*.patch
fi
git diff --quiet || { echo "Unexpected changes in mobile/upstream" >&2; exit 1; }
