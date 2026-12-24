---
title: "Persistent Linux terminals"
description: "Use the Linux terminal service and reconnect to running processes."
---

Use the Linux terminal service and reconnect to running processes.

## Persistent local terminals on Linux

Linux builds place `jegd` and `ja` beside the editor. Keep all three together
when installing or updating Jeg. Local interactive shells start or reuse
the per-user daemon automatically. Concurrent clients serialize startup and
check the protocol version before creating or attaching a shell. Run
`ja ready` to start or check the service and print its PID. Set
`JEG_TERMINAL_SERVICE=0` before launching the editor to opt out. Tasks,
remote shells and headless runs keep their existing backends.

If startup or attachment fails, the editor logs the reason and opens a
native shell without a service address. The native shell cannot reconnect.
`ja shell [ID]` uses the same startup and session checks from a tty and
reports fallback on stderr.

With workspace restoration enabled, reopening a saved service terminal
reattaches to its live process. Closing the relay leaves the process running.
Use `ja ls --json` to find it even after closing its tab. The service address
is separate from the workspace terminal ID used by UI mod commands.
Editor shells start kept. `ja park ID` leaves the live shell running and
available via `ja attach ID`, but disables editor reattachment and marks it
for loss on daemon restart. `ja keep ID` restores both while it is live.
`ja kill ID` terminates the session. After daemon loss, `ja ls` distinguishes
a replacement shell (`Recovered`) from an unkept session (`Lost`).
A recovered session has a new process and no replay of the old command,
environment or output. A kept session lost to a crash or reboot gets a
fresh shell in its last recorded directory at the same address. Recovery
requires an accessible directory and a working default shell. Exited and
killed sessions stay closed.

```sh
id=$(ja run --keep --label jeg.space=dev --label jeg.tab=logs -- sh)
ja send "$id" $'pwd\r'
ja read "$id" --lines 20
ja label "$id" purpose=example
ja attach "$id"
```

Use `ja keep ID` to enable recovery or `ja park ID` to disable recovery while
leaving the process running. `ja kill ID` stops it. `ja wait ID` reports its
final status. A nested `ja run` inherits its parent from `JEG_TERMINAL`.
Parent exit or kill closes dependent children, including kept ones.
Pass `--outlive-parent` to start an independent child. Labels are metadata.
Space and tab placement require a workspace consumer.

The private directory defaults to `~/.local/state/jeg/core-v1`. Set
`JEG_CORE_HOME` to the same absolute, owner-only directory for all clients
and the daemon to isolate a profile. The directory contains a Unix socket
and a metadata journal. Labels and paths are stored in plain text. Keep
secrets out of labels. Terminal output, launch arguments and environment
values are excluded from recovery data. Local programs running under your
user ID can access the service. UI mods retain their existing grants.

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
