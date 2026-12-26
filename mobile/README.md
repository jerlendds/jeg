# Jeg for Android

Install `mobile/target/jeg.apk` on an ARM64 phone running Android 8 or newer.

## Launcher

Tap Orbit on the launcher or in agent chat to change its ASCII color or mood
and preview **Blink**, **Hop** or **Spin**. Tap **Save** to keep your settings on this phone.

Choose **Android shell** for a local terminal or **LAN settings** or **SSH settings**
to connect a computer. Jeg reconnects to the last paired computer on startup.
Choose **Resume terminal** if the saved session is running, or use **Sessions**,
**New terminal** or **Files**. Press Back from the terminal or choose **⋮ → Launcher**
to return. The command palette also has **Jeg: Launcher**.

Activity shows terminal and mobile mod opens over the last seven calendar days.
**Overview** combines both counts. Choose **Terminals** or **Mods** to filter
the chart. Today is circled on the right. Opening a terminal again counts as
another open. Only daily totals are stored on the phone.

The bottom bar opens **Terminal**, **Editor** and **Settings**. Tap **Home**
to scroll back to the top of the launcher.

The first four synced screens appear alphabetically under **Mobile mods**.
Tap **All screens** for the full list or **Sync now** to request a refresh.

## Agent chat

Install the matching APK and run the rebuilt Linux jegd listener under your
usual account. On a paired LAN connection choose **Agent chat** on the
launcher or **Agents: Chat** in the command palette. Codex runs on the PC
with the PC account's configuration, permissions and sign-in. The phone
needs no model API key. The listener needs `codex` on PATH or an absolute
`JEG_CODEX` executable path. The terminal service needs the provider CLIs
on its own PATH. For a local test of the bridge, use
`JEG_TEST_CODEX=1 bash mobile/tests/direct.sh` with Codex CLI 0.180.0.
This test uses a temporary Codex home and a local model stub.

In a Codex conversation, tap the photo icon to attach one image. Tap
**Image attached · Remove** to discard it or choose another photo to replace it.
**Send** or **Steer** sends the image with any text you entered. The transcript
shows an image marker. Update both the APK and the LAN listener for attachments.

- Choose **New Codex conversation** and select a folder, or tap a saved
  conversation. Scroll back with **Earlier messages**. Codex persists threads
  on the computer after the first message. A dot marks loaded threads.
- **Send** starts a turn. **Steer** adds input to the current turn and **Stop**
  requests interruption. A lost acknowledgement can mean a message already
  arrived. Check history before sending again.
- Tap **Review request** to allow once or decline a command or file change.
  Other interactive Codex requests are unsupported. Tap a message to copy
  text, a command to inspect output or a changed file to see its diff and
  open the editor. Long text is clipped to the latest 64,000 characters.
- With a running shared Codex daemon, **Terminal → This Codex conversation**
  opens or reuses a jegd PTY running the Codex TUI for the same saved thread.
  Use **Agents: Return to Codex chat** in that terminal, or select the linked
  thread under **Agent chat**. A thread owned by an independent local CLI
  may need to be closed there before resuming it in another server.
- The listener detects the Codex control socket under `CODEX_HOME` or
  `~/.codex` and connects locally. Set `JEG_CODEX_PROXY=1` to require this
  socket or `JEG_CODEX_PROXY=0` for standalone stdio. In standalone mode
  **Terminal** opens a separate project shell. No Codex TCP port is needed.
- **Start agent in terminal** launches Codex, Claude Code, OpenCode, Gemini
  CLI or the default shell. Install and sign in to each CLI on the PC first.
  Direct and SSH connections can also select a live terminal. Linked Codex sessions
  open their structured conversation by default. Live PTY chat groups recognized
  prompts and replies into bubbles. Unmarked output appears as terminal text.
  The app asks before sending input with Enter, which can
  execute commands. Tap **Keys** to return to the full terminal for interactive
  menus and approvals. Use **Agents: Chat with this terminal** to switch back.
  Structured history, diffs and steering are specific to Codex on direct LAN.

### Share Codex conversations with a mobile mod

Try [the example](examples/agents.js) as
`~/.config/jeg/mods/mobile/agents/View.js`. Choose **Share… → Codex conversations**
when launching it, then select the conversations to disclose. A mod can store
the shared metadata in its phone files. Ordinary launches share nothing.

```js
import { agents } from "jeg";
const threads = agents.list();
if (threads.length) agents.send(threads[0].id, "Summarize progress.");
```

`agents.list()` returns a frozen launch snapshot of selected IDs, titles,
working folders and status. `agents.send(id, text)` closes preview and
proposes a message of up to 4,096 characters. The Workbench checks the
original host and selected IDs, then asks for confirmation before sending.
Mods cannot answer approvals or access the terminal through this API.

## Terminal

The subtitle **Local** means you are using
the phone’s `/system/bin/sh` under the app’s UID. Its home is the app’s files
directory. A project and host in the subtitle identify a remote PTY. Programs
can change the title above it. Swipe right from the middle of the left
edge, or tap the session count on the right to switch terminals. The checkmark
shows the current terminal. Swipe left, tap outside the drawer, or press
Back to dismiss it. The shortcut strip keeps its own horizontal gestures.

## Code editor

Open **Mobile mods → Code editor** on a paired LAN connection. The built-in
editor works even when the mobile scripts directory is empty. The drawer pins **Mobile Mods** above the current project. Tap **Mods**
to jump back to it, or **Add** to open a project without a terminal.
After disconnecting, Code editor opens the last synced screens read-only.
SSH files are also read-only. Direct LAN connections support saving. Tap the menu icon or swipe right from the
left edge to open the project tree. Expand folders, filter the expanded tree,
or tap **Add** on the left rail to switch between project roots.

Keep up to eight files open. Tabs retain edits, selections and undo history
while switching. A dot marks unsaved changes. Long-press a tab to close it.
Use the disk icon to save the active file. The padlock toggles read-only mode.
Back closes the drawer or search first, then checks all files for unsaved edits.

The bottom strip has the command palette, indent, Shift, arrows and punctuation.
Tap Shift and then an arrow to extend the selection. Tap Shift again to move
without selecting. Swipe the strip horizontally for more symbols.

For language tools, open the containing project in the matching desktop Jeg
build with its language server running. Use the updated jegd listener and CLI.
Save the phone file, place the cursor and tap the **LSP** icon beside Save for completions, symbol
info or diagnostics. Selecting a diagnostic moves the cursor. A completion
edits the phone buffer and takes effect on disk when you save. Only plain
text completions are supported. The desktop buffer must match disk.
Synced JavaScript screens have no access to these requests.

## Sync a mobile screen

In a paired **desktop** terminal, ask an agent to create
`~/.config/jeg/mods/mobile/<name>/View.js`. The pinned project shows the
selected entry point for each synced screen. For duplicate names, Jeg selects
`<name>.js` first, then `<name>/View.js`, then `<name>/main.js`.
Update both jegd and the APK for the pinned project to show source paths.
Clean tabs refresh when the PC source changes. Unsaved edits stay in the tab.
Tap **Run** to preview the current buffer, including unsaved edits, after
confirming access to that screen’s phone storage.
Desktop mods stay in
`~/.config/jeg/mods/` and skip the reserved `mobile` directory.
From this repository, try the [task list](examples/tasks.js).

```sh
mkdir -p ~/.config/jeg/mods/mobile/tasks
cp -n mobile/examples/tasks.js ~/.config/jeg/mods/mobile/tasks/View.js
```

Connect via SSH with SFTP enabled or with direct TLS to the updated jegd. In the Android command palette
choose **Mobile mods → Open screen** and select **tasks**. Tapping a task
removes it and saves the list. Edit the JSON array in the phone's local
terminal under `$HOME/mobile-data/<computer fingerprint>-tasks/tasks.json`
and reopen the screen. On direct TLS, **Share… → Desktop panes** also supplies a read-only snapshot
of the focused desktop window at launch via `jeg app do host.snapshot`.
The jegd service needs the Jeg CLI on PATH for that option.

Each screen is one self-contained QuickJS module with a default view class.
Names accept 1–64 ASCII letters, digits, underscores and hyphens. Up to
64 files can sync, 64 KiB each and 512 KiB combined. The foreground workbench
checks at connection and resume, then every five seconds over direct TLS or every 30 seconds over SSH. A failed check keeps
the previous cache and retries after 30 seconds. Reopen the screen to use a
new version. Removing a source removes its launcher on the next successful
sync. Phone data stays on the device. SSH reads the same folder under the SFTP home directory. Each SSH host key and login has separate phone storage from direct TLS. Use **Sync now** to refresh the open picker.

Import `mobile` from `"jeg"` in a synced screen. `mobile.read(filename)`
returns UTF-8 text or an empty optional value for a missing file.
`mobile.write(filename, text)` replaces a file in that screen's own directory
(up to 32 files of 256 KiB each). Use simple filenames without path separators.
`mobile.panes` is null unless you shared the pane snapshot. The regular
phone `view.js` has no mobile storage or desktop access.

## Mobile scripts

A paired LAN screen can run approved Bash and Python files on the Linux host.
SSH and offline previews have no script connection. Scripts run as the
listener's user with access to that account's files and network. Review the
screen, its scripts and their dependencies before granting access. Treat any
script input as untrusted. The permissions limit synced JavaScript. A paired
device owner already has terminal and file access.

Place scripts in `~/.config/jeg/mods/mobile/<screen>/`, even for a standalone
`<screen>.js`. From the repository root, print the approval for the exact files
you reviewed with `python3 mobile/approve-script.py edmonton feed.py`. Merge
the printed entry into `~/.config/jeg/mobile-mod-permissions.json`. This is a
JSON object keyed by screen name. Each entry has a `view` digest and a
`scripts` object mapping filenames to digests. Digests are SHA-256 encoded as
unpadded URL-safe Base64. The listener checks them on every invocation.
Removing an entry blocks future runs. Editing either file requires a new
review. Refresh and reopen after changing screen code.

Call `mobile.runScript(filename, input, intervalSeconds)` from a constructor
or tap handler. The input defaults to null. The interval defaults to zero
for a single run. Set it to 5–86400 seconds for polling while visible. Each
view has one active request or subscription. Another call replaces it.
`mobile.stopScript()` stops polling and discards pending results. A command
already running on the computer may still finish.

```js
import { mobile } from "jeg";
import { div } from "gpui-kit";

export default class Status {
  constructor() {
    this.status = "Checking…";
    mobile.runScript("status.sh", { brief: true }, 30);
  }
  onScript(result) {
    this.status = result.ok ? result.stdout.trim() : result.error || result.stderr;
  }
  render() { return div().p(16).child(this.status); }
}
```

The host runs the approved bytes through Bash or isolated Python 3 in the
screen directory with a minimal PATH and UTF-8 locale. Read one JSON value
from standard input. Input is limited to 8 KiB, runtime to eight seconds,
and stdout and stderr to 64 KiB each. `onScript` triggers a redraw. Process
results include `script`, `ok`, `code`, `stdout` and `stderr`. Permission,
connection and execution errors include `script`, `ok: false` and `error`.

### Edmonton transit

Copy [View.js](examples/edmonton/View.js) and [feed.py](examples/edmonton/feed.py)
to `~/.config/jeg/mods/mobile/edmonton/` and approve them as described above.
The map polls [ETS vehicle positions](https://gtfs.edmonton.ca/TMGTFSRealTimeWebService/Vehicle/VehiclePositions.pb)
every 30 seconds while visible. It hides positions older than three minutes.
Tap a gold marker to see the fleet number, heading, reported stop ID and
age of the fix. In a cluster the map picks one bus. Tap an empty area to
centre and zoom, or use **+** and **−**. Select a route number to fit its
line, **City view** to zoom out, or **Overview** to see all buses.
**All routes** includes routes with no current GPS reports. When more than
350 buses report at once, the overview keeps roads and vehicle positions
visible and draws route lines only after you choose a route.

The map includes simplified arterial roads from the [City of Edmonton Road Network](https://data.edmonton.ca/Transportation-Infrastructure/Road-Network/9j8t-zm52)
and schematic landmarks. Each line uses the most frequent scheduled shape,
so variants and detours may differ. The reported stop is not an arrival prediction.

To update the map, download the [City of Edmonton GTFS archive](https://gtfs.edmonton.ca/TMGTFSRealTimeWebService/GTFS/gtfs.zip),
edit `map.js` as needed and regenerate `View.js` from the repository root.

```sh
python3 mobile/examples/edmonton/roads.py /tmp/edmonton-roads.json
python3 -B mobile/examples/edmonton/build.py /path/to/gtfs.zip /tmp/edmonton-roads.json
```

Review the output and refresh the installed approval. To exercise the live
feed through an isolated paired listener and the QuickJS renderer, run
the following commands from the repository root while buses are operating.

```sh
export JEG_TEST_EDMONTON="$(mktemp -d)/response.json"
bash mobile/tests/direct.sh
(cd mobile && cargo test --locked --lib edmonton)
```

## Open the command palette

Swipe up from the **bottom center of Jeg**, just above Android’s navigation
bar or the keyboard. Start on the shortcut strip and swipe up about two key
heights. You can also tap **⌘** in the terminal header or press **Ctrl+Shift+P**.
Swipes starting above the bottom 88 dp still scroll the document or terminal.

The drawer slides up from the bottom and fills two thirds of the screen
when space permits. The keyboard stays hidden until you tap the bottom
search field. With a physical keyboard, start typing to filter commands for
the current screen. Try `font` in a terminal, `find` in a file or `reload` in a GPUI
preview. Search accepts words in any order. Recently run commands appear first,
including in filtered results. Jeg remembers the last 64 distinct command
titles locally across the workbench and preview. Tap a result or use **↑** and
**↓** followed by **Enter** to run the highlighted command.

Tap **×** to clear the query. With an empty field it closes the drawer.
You can also tap above the drawer or press **Esc**. Search stays separate
from shell and editor input. Leaving an edited file still asks before
discarding changes.

## Pair a Linux computer

1. In the Linux editor, press **Ctrl+Shift+P** and select **jeg: pair mobile
   device**. Choose the Wi-Fi, Ethernet or VPN address your phone can reach
   and check the port. The default is `7643`.
2. Click **Start and show QR code**. If a matching listener is running,
   click **Show QR code**. Keep the dialog open. A new listener includes
   the current local workspace folders in **Files → Places**.
3. In Jeg on your phone, open **LAN settings**. Name your
   phone, tap **Scan QR code**, check the computer's address and tap **Pair**.
   To skip camera access, use **Copy code** on the computer, paste the full
   code into the phone and tap **Pair with code**.
4. When Jeg shows the paired device, you can close the dialog. Choose a
   running session or **+ Terminal** on your phone. The phone remembers the
   computer and session and retries temporary connection failures.
   **Disconnect** stops automatic reconnection.

Mobile access stays on when the editor closes. Reopen **jeg: pair mobile
device** to see online devices, **Revoke** a phone or **Stop access** for
all phones. Stopping the listener preserves pairings and desktop terminals.
If an older `jegd listen` is running, stop it once with Ctrl+C and click
**Refresh**. A loopback listener only accepts local connections. Stop it
before choosing a shared network in the dialog.

The Linux editor automatically sets up the local terminal service. Use
**jeg: terminal sessions** in its command palette to open a phone session on
the desktop. Closing that terminal tab ends the shell on both devices.
Hide the panel or quit the editor to keep it running. **jeg: restart shell**
starts a fresh shell in one terminal. **jeg: restart daemon** stops programs
in all local terminals and opens fresh shells for kept sessions.

### Pair from a terminal

These examples run from the Jeg repository root after
`./dev/build.sh --strict`. For an installed Linux build, use
`~/.local/jeg.app/libexec/jegd` and the matching `ja`. Run the commands as
the Linux user who runs Jeg.

1. Choose the computer’s reachable Wi-Fi or VPN address. In one terminal,
   replace the example address and keep the listener running.

   ```sh
   ip -brief address
   ./zed/target/debug/jegd listen --bind 192.168.1.20:7643 --project "$PWD"
   ```

2. In a second terminal on the same computer, generate a one-use code.

   ```sh
   ./zed/target/debug/jegd pair
   ```

3. Open **LAN settings** on the phone. Give the device a name.
   Tap **Scan QR code**, or paste the complete `JEG1|…` line into the pairing
   field and tap **Pair with code**. Confirm the address and port. Camera
   permission is optional. The scanner decodes frames locally.

### Access and revocation

**Pair only devices you trust with your entire Linux account.** A paired phone
can operate shells, start new ones and read or modify the account’s files.
The QR and text code include the address, port, TLS certificate pin and a
random secret. The code expires after five minutes, on use, when replaced or
when the listener stops. Closing the pairing dialog cancels its unused code.
A changed TLS identity blocks login. Verify the
computer and pair again if you deliberately replaced its identity.

The app encrypts each saved device credential using Android Keystore. On the
computer, the private `JEG_CORE_HOME` directory holds the TLS identity and
device verifiers. Use the following commands to inspect or revoke a phone
while the listener is running.

```sh
./zed/target/debug/jegd devices
./zed/target/debug/jegd revoke DEVICE_ID
```

Revoking a device disconnects its active channels and rejects future logins.
On the phone, **Forget** removes the saved login locally. Revoke lost or
retired device IDs on the computer as well.

### Listener and network settings

- The network listener is opt-in. Its default `127.0.0.1:7643` only accepts
  connections from the computer itself. Choose an explicit LAN or VPN IP and
  port for the phone. With a wildcard bind such as `0.0.0.0:7643`, advertise
  a reachable address with `jegd pair --host 192.168.1.20`. To omit the QR,
  add `--no-qr`. Keep the listener on a trusted network.
- Ctrl-C in the listener terminal stops mobile access. Local Jeg and `ja`
  continue to use the private Unix socket. The listener reuses that daemon
  or starts it on demand. Direct pairing requires no SSH server, Python,
  SFTP or socket path on the phone.
- On GrapheneOS, enable **Settings → Apps → Jeg → Permissions →
  Network** in the profile running the app. A socket error with `EPERM`
  can occur before the phone reaches the computer. Check Wi-Fi routing,
  VPN rules and the host firewall if the address is unreachable.
- Run `hostname` or `uname -n` and `ja ls --json` on the intended computer
  if sessions are missing. Make sure the listener, desktop and CLI use the
  same account and the same `JEG_CORE_HOME`. Desktop shells started outside
  the service cannot be attached retroactively.

## Use the terminal

Tap the terminal to type. The keyboard button shows and hides the keyboard.
Printable characters, Enter, Backspace, cursor keys and hardware keyboard
events go directly to the PTY. The shell controls echo, including password
prompts.

- Tap the **four arrows** to open the direction pad over the grid. Hold a
  direction to repeat. Tap **Shift** on the pad, then **←** to send Shift+Left.
  Shift stays on for repeated arrows until you tap it again or close the pad.
  Tap the four arrows again or the grid to close it.
- **ctrl** and **alt** modify the next key. Tap the clipboard to paste and
  long-press terminal text to select it. The blue return arrow sends Enter.
- Swipe the left group for Home, End, Page Up, Page Down, Delete, Insert and
  F1–F12. The dots show the current page.

Copy a screenshot, focus the Codex prompt and tap **Paste** on the shortcut
strip. You can also tap a screenshot in a keyboard that supports image
insertion. **Ctrl+Shift+V** pastes the clipboard. **Ctrl+V** uses a phone
image when present and retains its terminal behavior otherwise.

Wait for **[Image #1]** in Codex before submitting. Jeg uploads the image
and pastes the resulting path without pressing Enter. If your phone only
saved the screenshot, use **photo icon → Choose image…** to pick it from Files.
The photo icon also offers **Paste clipboard image** for mislabelled URI clips.

If Firefox reports an unavailable clipboard image, long-press the original
and choose **Share image → Jeg**. Switch to the intended Codex terminal,
tap **Paste** and confirm the destination. Sharing alone does not upload
the image. Choose **Discard** to drop the pending share.

Local images go in the app cache. Remote images go to a private temporary
file under `/tmp` on the computer using the updated `jegd` for LAN or SFTP
for SSH. Update and restart the host daemon before using LAN image paste.
Files remain available for the TUI to read until removed or cleaned up by
the system. Jeg samples large images to at most 2048 pixels per side and
uses JPEG if the PNG exceeds 2 MiB. The source file limit is 64 MiB.

The terminal uses Termux’s emulator and Android canvas renderer with UTF-8,
ANSI styles, indexed and 24-bit colors, scrollback, bracketed paste and an
alternate screen for apps such as Vim. New shells advertise
`TERM=xterm-256color` and `COLORTERM=truecolor`. In an existing shell that
needs the hint, run `export COLORTERM=truecolor`.

Spread two fingers to enlarge text or pinch to fit more. The starting size
targets about 76 columns in portrait. The app remembers zoom and resizes the
PTY. Tap the title to see columns × rows and font size. Use **⋮ → Reset text
size** to fit the screen again.
Resizing affects any desktop attached to the same PTY. The local terminal
keeps up to 3,000 rows. The Linux daemon retains the last 256 KiB of output
for replay. Old output may be truncated, especially in full-screen programs.
During a direct connection, Android keeps the three most recent terminal grids
and their scrollback in memory. Returning to one resumes at the last displayed
byte. A host restart or a gap larger than the host replay buffer requires a
fresh grid. Disconnecting or closing the activity discards the cache.
**⋮ → Reload terminal** discards that grid and replays the available host output.

Android screenshots include terminal output, project files, and previews.
Check for sensitive information before sharing. The live pairing camera
continues to block captures.

## Appearance

Open **⋮ → Appearance** in the terminal, the palette icon in the editor, or
**Theme** in a running GPUI preview. New installs start with **Jeg Dark**.
Choose **Light** or **Dark** to keep one appearance. **System** remembers a
theme for each and follows Android. Changes keep the terminal, unsaved editor
buffer and running QuickJS view in place. Indexed ANSI colors follow the
palette. Programs keep the explicit RGB colors they printed.

Connect to Linux and tap **Appearance → Import desktop themes**. Jeg finds
your home in Places or uses the SFTP home over SSH. If the location is
ambiguous, choose your home once for this import. The app scans both Jeg
and Zed under `~/.config/{jeg,zed}/themes/` and
`~/.local/share/{jeg,zed}/extensions/installed/*/themes/`. It copies JSON
families up to 512 KiB each, keeps your current appearance, and reports
installed, duplicate and skipped themes. Use **System** to see both light
and dark variants. Built-in desktop themes without JSON files aren't included.
Repeat to add new themes. Existing names are preserved. To replace a file,
use the individual import below.

**Import JSON theme** copies a file up to 1 MiB from Android Files. You can
also open a Linux project's JSON file and tap **⋮ → Apply theme**. This uses the
current editor text and only updates the phone's copy. Use **Save** separately
to write edits to Linux. Import again to pick up future changes on the host.

For a warm light theme, import [Paper.json](themes/Paper.json). The command
drawer, editor, terminal and GPUI preview all follow the active theme.

Both clients accept [compact Jeg palettes](../docs/content/mods/settings.md#portable-themes)
and native Zed theme families. Compact themes use the filename, and Zed
families use the names in `themes`. The app watches `$HOME/themes/*.json`
and `$HOME/appearance.json` in the **local Android shell**. Editing those
files updates the open UI. A malformed edit keeps the last working colors
while the app is running. Delete an imported file to remove its themes.

For example, save this object in `$HOME/appearance.json` to follow Android.
The same `theme` field works in Jeg’s desktop `settings.json`.

```json
{
  "theme": { "mode": "system", "light": "Jeg Light", "dark": "Jeg Dark" }
}
```

A single name such as `{ "theme": "Jeg Dark" }` also works. Theme choices
are local to each device.

## Choose a terminal folder

On a paired LAN connection, tap **New terminal** or **Places** in Files.
Tap a workspace to open it, or its arrow to browse inside. Type any absolute
host directory and tap **Browse** to inspect its subfolders, or use **Open
terminal** or **Open folder** to go straight there. **Parent** moves up a
level and **Locations** returns to the shortcuts.

The Linux editor publishes up to 24 local folders from Jeg’s recent projects
when a workspace opens or regains focus. The listener reads that list on each
request. Update both Jeg and the listener to see recents. Without that list
you can still use the current folder, configured shortcuts, home and root.

## Browse and edit host files

Open **⋮ → Browse files** to start in the Linux shell’s current directory. Use
**Parent** to leave it, tap **Go to** to enter an absolute directory, or use
**Places** to jump to a project, the home directory or `/`. Repeat
`--project DIR` on the listener to add shortcuts. You can browse other
directories with the Linux account’s permissions, including hidden files and
directories. The direct file browser omits the daemon’s private state.
The terminal icon starts a shell in the displayed directory.

Without a terminal folder, Files opens the first configured location. The ring
shows the current directory’s item count by file type. Tap a category to filter
the list and **All** to restore it. Categories use filename extensions and
include only immediate children of the displayed directory.

Direct connections can open and save existing UTF-8 text files up to 512 KiB.
Saves require a writable, owner-held regular file with a single hard link
and a writable parent. The editor preserves ordinary permission bits and
writes via a temporary file in that directory. If the content changed on the
computer, review the disk version, reload or confirm replacing that version.
A lost connection never automatically repeats a save or terminal input.
Open **⋮ → Find or go to line** and use the down arrow to find the next match, or enter `:42` to jump to line 42.

## Optional SSH connection

Go to **Connections → SSH settings**. Enter the host, SSH port, Linux user
and password or private key. The default socket comes from `JEG_CORE_HOME`
or `$HOME/.local/state/jeg/core-v1/core.sock` on the SSH host. Leave the
override blank for automatic discovery. The SSH relay uses Python 3, an
ECDSA P-256 server key and SFTP. It supports the same terminal grid and
read-only source review. For host editing and reconnects, use direct pairing.

With jegd running, tap **+ Terminal** in the SSH session list, **New terminal**
in the drawer, or **Terminal: New shell** in the palette. Choose the current
folder, home, or another absolute path. In Files, **+ Terminal** starts in the
displayed folder. The shell runs under jegd and stays available after SSH
disconnects. Reconnect and select it from the session list to resume.

SSH remembers a first-use fingerprint after successful login. A change
shows both fingerprints. Verify the new key on the computer with
`ssh-keygen -lf /etc/ssh/ssh_host_ecdsa_key.pub` before using
**Accept risk and connect**. **Saved hosts → Forget host** clears a saved
fingerprint. Jeg keeps the password or unlocked key in memory for the
active SSH connection so it can sign back in after an app switch. It checks
the same fingerprint and resumes reading the terminal without resending
input. Disconnecting or Android killing the app ends automatic sign-in.

## Edit a GPUI view

Tap the **phone with code brackets** beside the photo icon or **⋮ → Edit view.js** to edit the app-private `view.js`. **Save**
writes it atomically. **Run** saves and launches a fresh QuickJS preview.
A failed reload shows the error and preserves the last successful preview.
Only run trusted code. Editing files on the Linux host does not automatically
evaluate them on the phone.

The preview uses the pinned gpui-mobile source, GPUI 0.3.0 and QuickJS.
It implements the shared desktop `gpui-kit` builders for `View`, `div`,
`v_flex`, `h_flex`, text children, padding, gap, alignment, backgrounds, text
size and color, rounded corners and synchronous click handlers with
`cx.notify()`. Desktop host services, controls and virtual lists are unavailable.

Use `canvas(width, height)` for lines, filled areas, dots, rectangles and
gradients. A root canvas without explicit dimensions scales to the viewport
width, up to 4×. Place labels or tap targets in its coordinate system with
`div().absolute().left(x).top(y).w(width).h(height).on_click(handler)`.
Use numeric dimensions. Stroke widths and radii stay in screen units.
The canvas accepts up to 4,096 operations and 8,192 path points within the
128 KiB view limit.

Read `theme()` inside `render` to pick up the current colors on each change.
`snapshot("theme")` also supplies the selected name and appearance. Mobile
views receive these values directly. Desktop mods need `settings.read`.

```js
import { View, v_flex } from "gpui-kit";
import { theme, snapshot } from "jeg";

export default class Workspace extends View {
  render() {
    const colors = theme();
    return v_flex().p(20).bg(colors.surface)
      .text_color(colors.accent).child(snapshot("theme").name);
  }
}
```

## Build and check

Use Linux x86-64, `patch`, JDK 17+, Rust 1.100.0, libclang, Android SDK platform 34,
build-tools 35.0.0 and Android NDK r27d. Set `ANDROID_HOME` and
`ANDROID_NDK_HOME`. Keep `target/debug.jks` to sign updates to the same install.

```sh
cd mobile
rustup target add aarch64-linux-android
./prepare.sh
cargo test --locked -p jeg-mobile -p jeg_theme
bash tests/themes.sh
mkdir -p target/command-tests
javac --release 17 -d target/command-tests java/Commands.java tests/CommandsTest.java
java -ea -cp target/command-tests dev.jeg.mobile.CommandsTest
./apk.sh
bash tests/direct.sh
bash tests/live.sh
```

The integration suites use temporary server state, disposable PTYs and
loopback listeners. Build the Linux binaries in `zed/target/debug` first.
The optional SSH suite also requires OpenSSH and Python 3.

To exercise the desktop bridge, open a disposable TypeScript project in Jeg
with vtsls running. Create and save a file containing the following three lines.
The last two deliberately exercise diagnostics and member completion.

```ts
const example = { count: 3 };
example.missing;
example.
```

Run `JEG_TEST_LANGUAGE_FILE=/absolute/path/to/test.ts bash tests/direct.sh`
with the CLI connected to that profile. The test reads the fixture without saving
changes. It checks symbol info, the suggested member edit and diagnostics.

To exercise the signed app on a fresh ARM64-capable Android emulator with
no saved host, build its separate instrumentation APK. Replace the example
serial with the disposable emulator’s serial.

```sh
bash tests/terminal-apk.sh
adb -s emulator-5554 install -r target/jeg.apk
adb -s emulator-5554 install -r -t target/terminal-tests.apk
adb -s emulator-5554 shell am instrument -w -e expected local -e appearance true -e commands true dev.jeg.mobile.tests/.TerminalUi
```

On a disposable Android 10+ emulator add `-e images true` before the test
package to exercise clipboard, keyboard and shared image insertion. This replaces
and clears the emulator clipboard.

The test checks a system screenshot in memory. The optional appearance test
temporarily selects a test theme, edits its JSON live, verifies the shell
and editor selection, and restores the original appearance file.
The optional command palette checks use Android 10 or newer. They exercise
the bottom-center swipe, filtering, input isolation, terminal dimensions,
and the editor’s discard prompt.

To test the remote grid including Vim, pair that emulator with a disposable
loopback server advertised as `10.0.2.2`, select a shell in a temporary
directory and supply its full `/tmp/…` path in place of `local`. With
`-e commands true` this also checks that Vim stays in insert mode across
command execution and dismissal. Tests type commands into the selected test
terminal. Check for the final `PASS` report.

The build fetches the pinned [Termux terminal libraries](https://github.com/termux/termux-app/tree/5b657c6adf4304e5198951ce815fe0205dcac29c)
and verifies their digest. Jeg supplies its own session adapter. Terminal
notices and license texts are included in the APK under `assets/licenses`.
