---
title: "Persistent Linux terminals"
description: "Use the Linux terminal service and reconnect to running processes."
---

On Linux, closing a terminal tab ends its shell, including any program using
that terminal on your phone. To leave it running, hide the panel or quit
Jeg. With workspace restoration enabled, saved terminal tabs reconnect
when you reopen the workspace.

## Find or restart a terminal

Press **Ctrl+Shift+P** in the Linux editor. These commands operate on the
computer running the editor.

| Command | What it does |
| --- | --- |
| **jeg: terminal sessions** | Search live shells by ID, process or directory. Select one to focus its tab or open it in a local workspace. Opening a parked shell marks it for recovery again. |
| **jeg: restart shell** | Replace the focused shell in its last directory, keeping the terminal ID and labels. If no service terminal has focus, choose one from the list. Dependent sessions end too. |
| **jeg: restart daemon** | Restart the local service. Running programs end across all its terminals. Kept terminals reopen with fresh shells. |

Both restart commands ask for confirmation. Restarting cannot restore a
program's state, command, environment or output. A kept shell needs an
accessible directory and a working default shell to recover. Exited and
killed sessions stay closed.

## Installation and updates

Keep `jegd` and `ja` beside the Linux editor. When Jeg launches, it checks
the bundled daemon, installs a copy at `~/.local/libexec/jeg/jegd` and
enables and starts `jegd.service` for your account. This needs no root
permissions. Jeg links `~/.local/bin/jegd` if the name is available. The
service uses a local socket. Mobile access is a separate opt-in.

Jeg shows a notification when it installs, updates, enables, starts or
repairs the service. Unchanged launches stay quiet. A managed daemon
switches to an updated build when its last shell closes. If a previous
standalone daemon is running, it keeps its shells until it exits. Use
**jeg: restart daemon** to apply a pending update immediately.

Run `systemctl --user status jegd.service` to inspect the unit, or
`ja ready` to start or check the daemon and print its PID. Run the bundled
`jegd install` to repeat setup manually. A custom `JEG_CORE_HOME` uses a
separate standalone daemon. Jeg can also start a standalone daemon when
the systemd user manager is unavailable.

Set `JEG_TERMINAL_SERVICE=0` before launching the editor to skip automatic
setup and use native terminals. To remove an installed service, save your
work, quit Jeg and run `jegd uninstall`. This stops its shells and keeps
the journal and pairing records. Launching Jeg again without the opt-out
will reinstall it.

Tasks and remote shells keep their existing backends. If local startup or
attachment fails, Jeg logs the reason and opens a native shell without a
service address. The native shell cannot reconnect. `ja shell [ID]` uses
the same startup and session checks from a tty and reports fallback on
stderr.

## Manage sessions from a terminal

`ja ls --json` includes closed sessions as well as live ones. After daemon
loss, `Recovered` means a replacement shell started at the same address.
`Lost` means a session without recovery ended. The service address is
separate from the workspace terminal ID used by UI mod commands.

```sh
id=$(ja run --keep --label jeg.space=dev --label jeg.tab=logs -- sh)
ja send "$id" $'pwd\r'
ja read "$id" --lines 20
ja label "$id" purpose=example
ja attach "$id"
```

Editor shells start kept. Use `ja keep ID` to enable recovery or `ja park ID`
to disable recovery and automatic reattachment while leaving the process
running. `ja restart ID` immediately starts a fresh shell at the same address.
`ja kill ID` stops it. `ja wait ID` reports its final status.
A nested `ja run` inherits its parent from `JEG_TERMINAL`.
Parent exit or kill closes dependent children, including kept ones.
Pass `--outlive-parent` to start an independent child. Labels are metadata.
Space and tab placement require a workspace consumer.

## Connect an Android phone

1. In Jeg on Linux, press **Ctrl+Shift+P** and run **jeg: pair mobile device**
   (`jeg::PairMobileDevice` in a keymap). This controls the computer running
   the editor, even in an SSH workspace.
2. Choose an address on a network your phone can reach. Check the port and
   select **Start and show QR code**. If mobile access is already running,
   select **Show QR code**. Starting access adds the current local project's
   folders as shortcuts in Jeg on your phone.
3. On the phone, open **⋮ → LAN settings → Scan QR code**, check the address
   and tap **Pair**. Alternatively, select **Copy code** in Jeg and paste it
   into **Pair with code** on the phone. Leave the dialog open until it
   shows the paired phone. Each code works once and expires after five
   minutes. Closing the dialog cancels an unused desktop code.

The listener continues running after you close Jeg. Reopen the command to
see paired devices. **Revoke** disconnects a device and removes its access.
**Stop access** disconnects all phones and stops the listener, preserving
desktop terminals and saved pairings. If an older listener is running,
press Ctrl+C in its terminal once and select **Refresh** in the dialog.

### Pair from a terminal

You can also start the TLS listener from a terminal. Replace the example IP
with your computer's Wi-Fi or VPN address.

```sh
jegd listen --bind 192.168.1.20:7643 --project "$PWD"
```

Run `jegd pair` in a second terminal on that computer. Scan the QR or paste
the complete pairing code in Jeg on your phone. To bind all IPv4
interfaces, specify `0.0.0.0:7643` and use `jegd pair --host 192.168.1.20`.
The default listener address `127.0.0.1:7643` only works on the computer.

**The phone has access to your Linux account's shells and files.** Add
`--project DIR` for each folder shortcut you want. The browser can go up
to the parent or jump to another absolute path. Tap **+ Terminal** to
start a shell in the current folder. The terminal handles keyboard input,
truecolor, scrollback and pinch resizing. The PTY size is shared with any
attached desktop. A direct connection can edit existing UTF-8 files up to
512 KiB and checks for conflicting saves.

Run `jegd devices` to see paired device IDs. Use `jegd revoke DEVICE_ID` to
disconnect a device and revoke its credential. The phone remembers the
computer's certificate pin and reconnects on temporary disconnects. Stop
the listener with Ctrl-C to end mobile access while keeping desktop shells
running. The separate SSH option uses Python and supports read-only SFTP
browsing.

## Local service state

The private directory defaults to `~/.local/state/jeg/core-v1`. Set
`JEG_CORE_HOME` to the same absolute, owner-only directory for all clients
and the daemon to isolate a profile. The directory contains a Unix socket
and a metadata journal. Labels and paths are stored in plain text. Keep
secrets out of labels. Terminal output, launch arguments and environment
values are excluded from recovery data. Local programs running under your
user ID can access the service. The optional listener stores its TLS identity
and paired-device verifiers in this directory. Keep the directory private.
UI mods retain their existing grants.

Rust consumers use `terminal::jeg_service::Backend` with the Linux `Client`
or the in-memory `Memory` fake. Attach returns metadata and the first chunk.
Pass `Frame.next` to Read for subsequent chunks. Each terminal retains the
last 256 KiB of raw PTY output in memory. Reads return up to 16 KiB and
flag a stale cursor with `truncated`. Replay can start mid-sequence and
does not reconstruct a full alternate screen. Input queues hold 64 KiB.
Both peers check the local UID. Protocol v1 uses a big-endian 32-bit length
and a JSON pair containing the version and request or result. The maximum
frame size is 4 MiB. The reference guide describes CLI behavior without a
wire schema. Compatibility with other binaries named `jegd` is unverified.
Use the matching pair built with Jeg.

[All mod documentation](../mods/index.md)
