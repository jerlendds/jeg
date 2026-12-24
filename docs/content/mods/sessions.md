---
title: "Spaces, tabs and machines"
description: "Manage workspace sessions and connect to remote machines."
---

Manage workspace sessions and connect to remote machines.

## Spaces and session tabs

A space links a saved workspace to a machine. A session tab remembers a
group of center panes in that workspace. File tabs and their unsaved buffers
remain under editor control. Closing a session tab removes its saved grouping
and leaves file tabs open. On Linux, closing a session tab or a space also
ends its open [local terminal shells](terminal-service.md) once no other
saved tab references them. Switching tabs or spaces keeps the shells alive.

Use the native `jeg::SessionCommand` action in your editor keymap. These
example bindings register the current local workspace, save another group
without switching to it, and cycle through the groups.

```json
[
  {
    "context": "Workspace",
    "bindings": {
      "ctrl-alt-s": ["jeg::SessionCommand", {"command": "new_space"}],
      "ctrl-alt-t": ["jeg::SessionCommand", {"command": "new_tab", "focus": false}],
      "ctrl-alt-right": ["jeg::SessionCommand", {"command": "next_tab"}],
      "ctrl-alt-left": ["jeg::SessionCommand", {"command": "previous_tab"}]
    }
  }
]
```

Use `next_space` and `previous_space` for other retained projects in the
window. Switching projects needs native multi-workspace support. Open the same
saved workspace in another window and select its session tab to follow split
changes. Each window keeps its own focus and zoom. Restoring creates missing
panes and moves items from surplus panes into the selected pane, including
unsaved edits. A missing workspace reports an unavailable session.

Local clients sharing a Jeg data directory use the revisioned document
`db/sessions/ja`. On first use Jeg backs up the previous local record to
`db/sessions/v1.backup` and leaves the original database entry intact.
If a command conflicts with another client, wait for the new layout and retry.

Other command values include `{"rename_space":"Work"}`,
`{"rename_tab":"Build"}`, `{"move_space":0}`, `{"move_tab":0}`, and
`{"select":"<space or tab ID>"}`. Positions start at zero. An empty name
restores automatic naming. `adopt_label` copies the active terminal's custom
title. `settle` and `unsettle` mark the current window's selection.
`close_tab` and `close_space` guard dirty workspaces and ask before removing
a space or its last tab.

The native action handles local workspaces. Remote revisions, linked mod
views and kept terminal addresses are available to Rust session providers.
Live remote and terminal service connections require separate backends.

### Remote machines

Use Remote Projects to connect through a named OpenSSH host or edit a saved
server. **Copy SSH Login Command** copies the host alias and optional user and
port. Review it before running it. Custom arguments, port forwards and passwords
are omitted. The command is unavailable for names requiring shell quoting.
Resolve host-key warnings with the host administrator before reconnecting.

The native Rust API in `remote::jeg_machines` keeps machine discovery separate
from opening a project. Pass approved settings and parsed aliases to
`Machines::discover` and use `list(true)` for persistent views. Callers own
storage of verified service identities. A changed service identity requires
explicit acceptance and a fresh verification. This does not override SSH trust.

Service status, onboarding, login, and Jeg service updates require a host
implementation of `Transport`. Unknown capabilities do not enable updates or
linger advice. The editor remote-server updater is independent. WSL paths are
translated only for the selected distro's UNC share. Removing a record does
not stop the guest. These native operations are unavailable to mod JavaScript.

[All mod documentation](../mods/index.md)
