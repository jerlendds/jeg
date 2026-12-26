# jeg

> jeg ~ **Noun** (_machinery_)
>
> Alternative form of ~~[jig](https://www.merriam-webster.com/dictionary/jig)~~ Zed.

**This is not a fork. This is a repository of scripts to automatically build [Zed-Industries/`zed` repository](https://github.com/zed-industries/zed) into binaries with a few additions such as a new extension surface for custom UI "mods", a mods marketplace, companion mobile app, etc.**

## Building Jeg

Use Bash, Git, `curl`, `jq`, and [Zed's platform build prerequisites](https://zed.dev/docs/development).

```sh
./dev/build.sh --strict --release
```

Run `./zed/target/release/jeg` after a release build or `./zed/target/debug/jeg` after a debug build. On Unix, `jeg` links to Cargo’s internal `zed` executable in the same directory. Keep both files together. The build does not install anything on your PATH.

On Linux, run `./install-desktop.sh` without sudo to add Jeg to your application menu. It uses the local release build if available, then tries debug. To select a specific executable, run `./install-desktop.sh /path/to/jeg`. The entry references the build and icon in place. Rerun the script after moving them or switching builds. Use `./install-desktop.sh --uninstall` to remove the entry.

On Linux, run `(cd zed && script/install-linux)` to build and install the bundle. The launcher is `~/.local/bin/jeg`. To install an existing local bundle, set `JEG_BUNDLE_PATH` to its archive and run `zed/script/install.sh`. For a non-stable bundle set `JEG_CHANNEL` to `preview`, `nightly`, or `dev`. Run `sh zed/script/uninstall.sh` with the same channel to remove the bundle and its launcher, keeping settings and data. On macOS, install Jeg.app in Applications and use **Install CLI Binary** to create `/usr/local/bin/jeg`. Windows packages provide `bin\jeg.exe`.

### Installed commands

| Platform | Stable editor and CLI | Local terminals |
| --- | --- | --- |
| Linux | `~/.local/bin/jeg` links to `~/.local/jeg.app/bin/jeg`, which starts `libexec/zed-editor` inside the bundle. | `libexec/ja` and `libexec/jegd` ship together beside the editor. |
| macOS | `/usr/local/bin/jeg` links to `/Applications/Jeg.app/Contents/MacOS/cli`. The editor is its sibling `zed`. | Native terminals |
| Windows | The installer adds the Jeg installation’s `bin` to PATH when selected. `bin\jeg.exe` and the `bin\jeg` shell wrapper launch the private `Zed.exe` in the installation root. | Native terminals |

The persistent service requires Linux. macOS and Windows omit `ja` and `jegd` and cannot reconnect to local service sessions. Jeg leaves the `zed://` handler with its existing owner. The Windows installer skips Zed’s Windows 11 Explorer extension.

The Linux installer links `~/.local/bin/ja` unless that name is already taken. Run `jeg --skill` for editor automation and `ja --skill` for terminals and machines. See the [command mapping](docs/content/mods/cli.md).

Manual Linux builds also produce `ja` and `jegd` alongside the editor. Keep all three together. On launch, Jeg installs or updates [the local terminal service](docs/content/mods/terminal-service.md) for your Linux account and enables it immediately with systemd. A notification appears when something changes. Existing shells can keep running while an update waits. Set `JEG_TERMINAL_SERVICE=0` before launch to skip setup and use native terminals.

Press **Ctrl+Shift+P** and run **jeg: terminal sessions** to find a running shell. Use **jeg: restart shell** for one terminal or **jeg: restart daemon** for all local terminals. Both ask before stopping programs. Closing a terminal tab ends its shell. Hiding the panel or quitting Jeg leaves kept shells running.

[Jeg for Android](mobile/README.md) includes a local shell, a truecolor terminal for Linux sessions, a file editor and a GPUI/QuickJS preview. On Linux, press **Ctrl+Shift+P** in Jeg and run **jeg: pair mobile device**. Choose a shared network and start access. On your phone, open **⋮ → LAN settings** in Jeg and scan the QR code. Paired phones can use your shells and edit files as your Linux user. Reopen the same command to revoke a device or stop mobile access.

The editor, Android app and QuickJS views share [portable themes](docs/content/mods/settings.md#portable-themes). Choose **Jeg Dark** or **Jeg Light**, or import a compact palette or Zed theme family. On the phone, open **⋮ → Appearance** in the terminal.

Run `./dev/test-install.sh` after Linux preparation to check install, upgrade and uninstall for all four channels. For a native smoke test, also build the packaged CLI with `(cd zed && cargo build --locked -p cli)` after a debug build. Run `./dev/test-install.sh zed/target/debug --window` from this repository to stage the binaries in a temporary profile, check help, reconnect a PTY and verify an editor window. Omit `--window` on headless hosts. Debug builds read assets from the checkout.

To check the service after a Linux release build, run `cargo test --locked --manifest-path zed/Cargo.toml -p jeg_core`, `python3 overlay/crates/jeg_core/tests/live.py zed/target/release` and `python3 overlay/crates/jeg_core/tests/service.py zed/target/release`. The scripts exercise real PTYs and a private installation with a simulated systemd user manager.

`get-repo.sh` resolves the tag in `upstream/stable.json` through the public GitHub API, verifies that it points to the pinned commit, and fetches only that commit at depth 1. The detached checkout lives in the ignored `zed/` directory. Jeg never merges or vendors Zed's history.

To prepare without compiling, run `./get-repo.sh` followed by `./prepare-zed.sh`. Preparation copies `overlay/` into the checkout, then applies `patches/*.patch` followed by `patches/<platform>/*.patch`, each in filename order. Each change is checkpointed only in the disposable checkout. A patch that does not apply stops the build; strict builds do not leave `.rej` files or continue with a partial patch. `JEG_PLATFORM=linux|macos|windows` selects a different patch stack for inspection, not a Cargo cross-compilation target.

Jeg disables client-side diagnostic uploads and usage metrics. This does not change how upstream cloud services handle requests when you use those services. Without a feed, **Check for Updates** and release notes open [Jeg Releases](https://github.com/jerlendds/jeg/releases). Release builders can set `JEG_UPDATE_FEED` at compile time to an HTTPS base URL that serves Jeg packages via `GET /releases/<channel>/latest/asset?os=<os>&arch=<arch>&asset=jeg`, returning `{"version":"<semver>","url":"<https download URL>"}`. Remote server downloads retain their upstream endpoint.

Serve the feed and download directly over HTTPS without redirects. For **View Release Notes Locally**, serve optional JSON at `GET /releases/<channel>/<version>/notes` (up to 256 KiB), for example `{"new":["Search tabs"],"fixed":["Restore focus"],"media":"https://example.org/search.png"}`. Items are plain text. Jeg caches valid notes by feed and version and uses Markdown Preview’s image cache for the optional illustration. If no valid notes are available, the error offers Jeg Releases.

In settings, `auto_update: false` disables background checks. With `auto_update: true`, `jeg_notify_only: true` requests approval before download. Manual checks in either manual-only or notify mode offer a download in the title bar. The default automatic mode uses the native installer for installed Linux Jeg bundles and Windows installations with the update helper. macOS bundles use the release page for replacement to preserve signatures. Source builds open Jeg Releases. Package maintainers should set `ZED_UPDATE_EXPLANATION` at build time or launch to display their update instructions and disable self-installation.

## Remote cores over SSH

Open a Linux SSH project and run **jeg: connect core** from the command palette. The action uses the project's SSH connection and remembers the machine ID and user ID for this workspace. If the core is missing, a Linux editor on the same CPU architecture can copy its sibling `ja` and `jegd` into `~/.local/share/jeg/core/` using `tar`. Both binaries must support protocol 1. An incompatible pair requires manual replacement. This action leaves editor updates and Zed remote server downloads alone.

The workspace reads the remote machine’s default `ja` session document and exposes a read-only snapshot to chrome. A disconnect hides its spaces. Reconnecting refreshes the snapshot. To retry a failed read, run **jeg: connect core** again.

After a Linux debug build, run the following checks from `zed/`. The SSH fixture requires OpenSSH client and server tools and creates temporary keys and a private profile on loopback.

```sh
cargo test --locked -p workspace --lib remote_snapshot_recovery
JEG_TEST_BIN="$PWD/target/debug" cargo test --locked -p remote --lib jeg_machines -- --include-ignored
```

## Native UI mods

Use **UI Mods: Toggle** in the command palette to open the native mods panel and
try the bundled **Project Health** mod. Zed's WASM extensions still work as
before. See [Native UI mods](docs/content/mods/index.md) for local installation, permissions,
and the JavaScript API.

## Updating the upstream pin and repairing patches

1. Change both `tag` and `commit` in `upstream/stable.json`, then run `./dev/build.sh`. If a patch fails, the build stops and leaves rejected hunks (`*.rej`) in `zed/`.
2. Resolve the hunks against the new source and remove the `.rej` files. Keep only changes that belong to the current patch in the checkout. To compile the current working state without refetching or reapplying patches, run `./dev/build.sh --prepared`.
3. Run `./dev/update_patches.sh`. It regenerates the current patch against its own baseline, then applies the remaining patches until the stack is ready or another patch needs attention. After the last repair, run `./dev/build.sh --strict` to verify the repaired stack applies from scratch before testing the editor.

To edit just one patch, run `./dev/patch.sh <name.patch>` or `./dev/patch.sh <platform>/<name.patch>`, then use the same save workflow.

<!--
## Roadmap *(just a braindump atm)*

- [ ] remove telemetry and mandatory proprietary cloud dependencies. clever implementation: uses ast-grep to structurally patch upstream Rust rather than maintaining a conventional divergent fork.
- [ ] Extension with native, GPU-rendered UI at runtime. Herdr builds much of its own interface using the same mod API available to users, including its sidebars, tab bar, menus and dialogs.
- [ ]
- [ ]
- [ ]
- [ ]
- [ ]
- [ ]
- [ ] visual workflow engine
- [ ] Database schema graphs
- [ ] Tracker
- [ ] Dashboard
- [ ] Color Picker
- [ ] PDF
- [ ] Wakatime
- [ ] SQLite Viewer
- [ ] Project notepad - ~/.jeg/exts/notepad/$HOME/target/dir
- [ ] NPM - dependency management
- [ ] Markdown PDF
- [ ] LaTeX Workshop
- [ ] Jupyter
- [ ] HAR analyzer
- [ ] Dependi - Empowers developers to efficiently manage dependencies and address vulnerabilities in Rust, Go, JavaScript, Typescript, PHP, Python, Dart, C#, F#, Elixir, Gradle (Java/Kotlin), and Terraform projects.

- [ ] Color Highlight - highlight web colors in editor
- [ ] AIsx
- [ ] Lean 4
-->
