#!/usr/bin/env bash
# Exercise the prepared Linux installer without touching a real profile.
set -euo pipefail
source "$(dirname -- "${BASH_SOURCE[0]}")/../utils.sh"
[[ $(uname -s) == Linux ]] || die "test-install.sh requires Linux"
scripts="$ZED_DIR/script"
grep -q JEG_BUNDLE_PATH "$scripts/install.sh" || die "prepare the Jeg checkout first"
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
export XAUTHORITY="${XAUTHORITY:-$HOME/.Xauthority}"
export HOME="$scratch/test profile"
bin="$HOME/.local/bin"
desktop="$HOME/.local/share/applications"
mkdir -p "$bin" "$desktop" "$HOME/.local/zed.app" "$HOME/.config/zed"
originals=("$bin/zed" "$desktop/dev.zed.Zed.desktop" "$HOME/.local/zed.app/editor" "$HOME/.config/zed/settings.json")
for file in "${originals[@]}"; do printf 'original\n' > "$file"; done

printf '#!/bin/sh\necho original\n' > "$bin/zed"
chmod +x "$bin/zed"
mkdir -p "$HOME/.local/share/zed" "$HOME/.config/jeg"
originals+=("$HOME/.local/share/zed/db" "$HOME/.config/jeg/settings.json")
printf '{}\n' | tee "${originals[-2]}" "${originals[-1]}" >/dev/null
sha256sum "${originals[@]}" > "$scratch/originals"
check_profile() {
  sha256sum --quiet -c "$scratch/originals"
  [[ $("$bin/zed") == original ]]
}

for channel in stable preview nightly dev; do
  export JEG_CHANNEL=$channel
  suffix="-$channel"
  variant="-${channel^}"
  if [[ $channel == stable ]]; then suffix=""; variant=""; fi
  app="jeg$suffix.app"
  entry="dev.jeg.Jeg$variant.desktop"
  mkdir -p "$scratch/$app"/{bin,libexec,share/applications}
  printf 'TryExec=jeg\nExec=jeg %%U\nIcon=jeg\n' > "$scratch/$app/share/applications/$entry"
  export JEG_BUNDLE_PATH="$scratch/bundle.tar.gz"
  for pass in 1 2; do
    for command in bin/jeg libexec/{zed-editor,ja,jegd}; do
      printf '#!/bin/sh\necho %s-%s\n' "${command##*/}" "$pass" > "$scratch/$app/$command"
      chmod +x "$scratch/$app/$command"
    done
    if [[ $pass == 2 ]]; then
      for missing in ja jegd; do
        tar czf "$JEG_BUNDLE_PATH" --exclude="$app/libexec/$missing" -C "$scratch" "$app"
        if sh "$scripts/install.sh" 2>/dev/null; then die "accepted missing $missing"; fi
        [[ $("$bin/jeg") == jeg-1 && $("$bin/ja") == ja-1 ]]
        check_profile
      done
    fi
    tar czf "$JEG_BUNDLE_PATH" -C "$scratch" "$app"
    sh "$scripts/install.sh"
    check_profile
    [[ $("$bin/jeg") == jeg-"$pass" && $("$bin/ja") == ja-"$pass" ]]
    for command in zed-editor jegd; do
      [[ $("$HOME/.local/$app/libexec/$command") == "$command-$pass" ]]
    done
    grep -Fqx "Exec=\"$HOME/.local/$app/bin/jeg\" %U" "$desktop/$entry"
  done
  # Only the bundle that installed the shared user service may remove it.
  owner="$HOME/.local/libexec/jeg/source"
  mkdir -p "${owner%/*}"
  ln -s "$HOME/.local/jeg.app/libexec/jegd" "$owner"
  printf '#!/bin/sh\nprintf "%%s\\n" "$@" > "$HOME/service-command"\n' > "$HOME/.local/$app/libexec/jegd"
  sh "$scripts/uninstall.sh"
  if [[ $channel == stable ]]; then
    [[ $(cat "$HOME/service-command") == uninstall ]]
    rm "$HOME/service-command"
  else
    [[ ! -e "$HOME/service-command" ]]
  fi
  rm "$owner"
  [[ ! -L "$bin/jeg" && ! -e "$desktop/$entry" && ! -d "$HOME/.local/$app" ]]
  [[ ! -L "$bin/ja" && ! -e "$bin/ja" ]]
  check_profile
done

if [[ -n ${1:-} ]]; then
  # Stage native Cargo artifacts in the stable release layout.
  export JEG_CHANNEL=stable
  export XDG_DATA_HOME="$HOME/.local/share" XDG_CONFIG_HOME="$HOME/.config"
  export XDG_CACHE_HOME="$HOME/.cache" XDG_STATE_HOME="$HOME/.local/state"
  export JEG_CORE_HOME="$scratch/core"
  stage="$scratch/jeg.app"
  lib="$HOME/.local/jeg.app/libexec"
  strip -o "$stage/libexec/zed-editor" "$1/zed"
  cp "$1/cli" "$stage/bin/jeg"
  cp "$1/ja" "$1/jegd" "$stage/libexec/"
  tar cf - -C "$scratch" jeg.app | gzip -1 > "$JEG_BUNDLE_PATH"
  sh "$scripts/install.sh"
  for command in "$bin/jeg" "$bin/ja" "$lib/jegd"; do
    "$command" --help > "$scratch/help"
    test -s "$scratch/help"
  done
  python3 "$JEG_ROOT/overlay/crates/jeg_core/tests/live.py" "$lib"
  printf 'Installed help and service reconnect passed.\n'
  if [[ ${2:-} == --window ]]; then
    profile="$scratch/profile"
    mkdir "$profile"
    # Debug builds resolve unembedded assets from the checkout.
    cd "$ZED_DIR"
    setsid "$bin/jeg" --foreground --user-data-dir "$profile" "$profile" > "$scratch/log" 2>&1 &
    launcher=$!
    trap 'kill -- "-$launcher" 2>/dev/null || true; rm -rf "$scratch"' EXIT
    for ((attempt=0; attempt<100; attempt++)); do
      kill -0 "$launcher" 2>/dev/null || break
      if compgen -G "$profile/zed-*.sock" >/dev/null &&
          timeout 5 "$bin/jeg" app list --profile "$profile" 2>/dev/null |
          jq -e '.value.windows | length > 0' >/dev/null; then
        printf 'Installed editor window opened.\n'
        break
      fi
      sleep 0.2
    done
    if ((attempt == 100)) || ! kill -0 "$launcher" 2>/dev/null; then
      tail -30 "$scratch/log" >&2
      die "editor window unavailable"
    fi
    kill -- "-$launcher"
    wait "$launcher" || true
    trap 'rm -rf "$scratch"' EXIT
  fi
  sh "$scripts/uninstall.sh"
  check_profile
fi

echo unrelated > "$bin/ja"
sh "$scripts/install.sh"
sh "$scripts/uninstall.sh"
grep -qx unrelated "$bin/ja"
check_profile
echo unrelated > "$bin/jeg"
if sh "$scripts/install.sh" 2>/dev/null; then die "replaced unrelated executable"; fi
grep -qx unrelated "$bin/jeg"
printf 'Jeg installation and coexistence checks passed.\n'
