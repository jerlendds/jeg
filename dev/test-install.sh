#!/usr/bin/env bash
# Exercise the prepared Linux installer without touching a real profile.
set -euo pipefail
source "$(dirname -- "${BASH_SOURCE[0]}")/../utils.sh"
[[ $(uname -s) == Linux ]] || die "test-install.sh requires Linux"
scripts="$ZED_DIR/script"
grep -q JEG_BUNDLE_PATH "$scripts/install.sh" || die "prepare the Jeg checkout first"
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
export HOME="$scratch/test profile"
bin="$HOME/.local/bin"
desktop="$HOME/.local/share/applications"
mkdir -p "$bin" "$desktop" "$HOME/.local/zed.app" "$HOME/.config/zed"
originals=("$bin/zed" "$desktop/dev.zed.Zed.desktop" "$HOME/.local/zed.app/editor" "$HOME/.config/zed/settings.json")
for file in "${originals[@]}"; do printf 'original\n' > "$file"; done

for channel in stable preview nightly dev; do
  export JEG_CHANNEL=$channel
  suffix="-$channel"
  variant="-${channel^}"
  if [[ $channel == stable ]]; then suffix=""; variant=""; fi
  app="jeg$suffix.app"
  entry="dev.jeg.Jeg$variant.desktop"
  mkdir -p "$scratch/$app"/{bin,libexec,share/applications}
  for command in bin/jeg libexec/zed-editor; do
    printf '#!/bin/sh\necho Jeg\n' > "$scratch/$app/$command"
    chmod +x "$scratch/$app/$command"
  done
  printf 'TryExec=jeg\nExec=jeg %%U\nIcon=jeg\n' > "$scratch/$app/share/applications/$entry"
  export JEG_BUNDLE_PATH="$scratch/bundle.tar.gz"
  tar czf "$JEG_BUNDLE_PATH" -C "$scratch" "$app"
  for pass in 1 2; do
    sh "$scripts/install.sh"
    [[ $("$bin/jeg") == Jeg ]]
    grep -Fqx "Exec=\"$HOME/.local/$app/bin/jeg\" %U" "$desktop/$entry"
  done
  sh "$scripts/uninstall.sh"
  [[ ! -L "$bin/jeg" && ! -e "$desktop/$entry" && ! -d "$HOME/.local/$app" ]]
  for file in "${originals[@]}"; do grep -qx original "$file"; done
done

echo unrelated > "$bin/jeg"
if sh "$scripts/install.sh" 2>/dev/null; then die "replaced unrelated executable"; fi
grep -qx unrelated "$bin/jeg"
printf 'Jeg installation and coexistence checks passed.\n'
