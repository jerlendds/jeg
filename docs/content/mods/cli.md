---
title: "CLI and offline checks"
description: "Validate a mod, inspect command schemas and automate Jeg with `jeg` and `ja`."
---

Validate a mod, inspect command schemas and automate Jeg with `jeg` and `ja`.

## CLI control and offline checks

Run `jeg --skill` for editor examples and `ja --skill` for Linux terminals.
The Linux aliases invoke the installed `jeg` on PATH.

| Editor command | Linux alias |
| --- | --- |
| `jeg commands [ID]` | `ja commands [ID]` |
| `jeg mod check DIR` | `ja check DIR` |
| `jeg app do ID [JSON]` | `ja do ID [JSON]` |
| `jeg app status` | `ja status` |
| `jeg screenshot FILE.png` | `ja shot FILE.png` |

Use an OpenSSH alias for a Linux host. Login can provision missing binaries
from the local installation and pins the machine and user IDs under
`JEG_CORE_HOME`. The CLI lists local and successfully enrolled hosts.
Subsequent commands require noninteractive SSH authentication.

```sh
ja machine login vps
ja machine ls
ja run --on vps --cwd /tmp -- sleep 30
ja exec --on vps uname -s
```

Remote run prints a qualified address such as `vps/t7`. Exec passes literal
arguments and preserves stdout, stderr and exit status. To inspect that
terminal, run `ja exec --on vps .local/share/jeg/core/ja read t7`.

```sh
jeg commands
jeg commands host.snapshot
jeg mod check ./mods/my-panel
jeg app list --profile /absolute/path/to/data
jeg app status --profile /absolute/path/to/data --window 1
jeg app do host.snapshot '{"topic":"focus"}' --window 1
jeg screenshot ./panel.png --window 1
```

Use `commands` for the user command registry, including argument schemas
and result types. Pass an ID to see one entry. Both schema lookup and
`mod check` run the matching editor executable before profile startup.
Checking a directory explicitly evaluates its modules in QuickJS. Use
trusted code. The checker reads the manifest, probes any required
`handleLink` export without calling it, and validates the initial render
with null props, empty state and no live workspace. For mods declaring
`settings.read`, the checker supplies the bundled **Jeg Dark** theme and
its [39 named colors](settings.md#portable-themes). It discards staged
writes and skips jobs and host actions. See `value.deferred` for untested
behavior. This command grants no permissions and ignores profile selectors.

For a running editor, pass the same data directory used with
`--user-data-dir` as `--profile`. Use the window IDs from `app list` within
that profile. Omit `--window` only for a single workspace. Status includes
focus, layout, overlays and configuration errors. `app do` uses the same
user command permissions as `--host-command`. Use `jeg -- app status` to
open files whose names would otherwise form a command.

Screenshots require a new output file and a visible window. The response
contains an absolute PNG path and pixel dimensions. Linux uses XComposite to read the selected
window's backing pixmap after a fresh frame. Native Wayland readback
is unavailable. macOS and Windows use GPUI window rendering. A failed
readback returns an error without falling back to a desktop capture.

```sh
jeg terminal list --machine local
jeg terminal run --cwd . -- /bin/cat
jeg terminal send local:t1 'hello'
jeg terminal read local:t1 --cursor 0
jeg terminal label local:t1 task=example
jeg terminal kill local:t1
jeg terminal wait local:t1 --timeout 10
```

Terminal commands use the separate Linux `jegd` service selected by
`JEG_CORE_HOME`. Replace `t1` with the returned address. A bare address
uses `local`. Unconnected machines fail without local fallback. Send writes
literal bytes without adding a newline. Read returns a byte array and a
next cursor. Wait reports the final status, with a timeout in seconds.
JSON results use `ok` and either `value` or `error`. Exit codes are 0 for
success, 1 for rejected commands or validation failures, 2 for CLI usage
errors and 3 for unavailable endpoints or transport I/O errors.

[All mod documentation](../mods/index.md)
