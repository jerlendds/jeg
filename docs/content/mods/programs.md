---
title: "Program identity and launchers"
description: "Configure terminal labels, icons and launch commands in `programs.json`."
---

Configure terminal labels, icons and launch commands in `programs.json`.

## Program identity and launchers

Save `programs.json` in the Jeg config directory to change terminal labels,
icons and launchers live. Deleting the file restores the defaults. A JSON or
validation error leaves the last valid catalog active and writes
`programs.json.error`.

```json
{
  "programs": {
    "lazygit": { "name": "Git", "tile": "#f05032" },
    "review": {
      "name": "Review 工具", "icon": "🪶", "tint": false,
      "color": "#ffffff", "tile": "#334155",
      "match": ["review-dev"], "run": ["review", "--interactive"]
    }
  },
  "shells": ["xonsh"],
  "interpreters": ["pipx"]
}
```

With `panes.read`, use `pane.program` for a terminal or `pane.agent.program`
for its reported agent. Agent lists and alert views can use the same program
object. Render `programIcon(program)` from `gpui-kit` beside `program.name`.
Use an editor icon name such as `terminal` or a Unicode glyph. An agent report
wins over a local foreground process, then the stored task command. Remote
terminals use reports and task metadata. Explicit keys beat aliases except
for the generic `agent` match used by Cursor.

With `features.read`, read `features.programs.knownAgents` for the current
project. Each entry has an ID, program, run arguments and nullable `installed`.
Keep secrets out of `run` because readers can see those arguments. With
`terminal.open`, invoke `programs.check` to check availability and subscribe
to `features` for the result. A successful check lasts up to one minute.
A failed check leaves availability unknown and can be retried immediately.
Catalog changes invalidate checks.

Use `pane.split` with `{ "launcher": "review" }` to launch by ID with
`terminal.open`. Each entry with a nonempty `run` array is a separate
launcher. Use an executable or a supported shell function, without aliases.
Checks and launches use the project’s Unix shell, interactive on Linux and
interactive login on macOS and remote hosts. Unknown shells fall back to
`/bin/sh`. After the program exits, the terminal opens an interactive shell.
Codex uses `--no-daemon` to keep sessions separate.

[All mod documentation](../mods/index.md)
