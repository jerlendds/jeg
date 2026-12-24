---
title: "Processes and HTTP"
description: "Declare named operations and constrain arguments, destinations and responses."
---

Declare named operations and constrain arguments, destinations and responses.

## Named process and HTTP operations

A mod must request `effects.run` in its manifest and receive that grant in
`mod-permissions.json`. Separately, define each allowed operation in
`mod-effects.json` in Jeg's config directory (64 KiB maximum). The outer
key is the mod ID. For example, this Linux configuration lets a panel display
the current UTC time.

```json
{
  "clock-panel": {
    "utc": { "kind": "process", "executable": "/bin/date", "args": ["-u"] }
  }
}
```

```js
init(_, cx) {
  if (cx.checking) return;
  this.job = cx.effect("utc", (fresh, result) => {
    this.label = result.error ?? result.stdout.trim();
    fresh.notify();
  });
}
```

Use `cx.effect(name, callback)` during init, events or jobs. Check mode throws
`effect-disabled`. Cancel with `cx.cancel(jobId)`. Reload and unload discard
pending callbacks. Each invocation checks the current grant and profile again.
Cancellation is best effort and cannot undo external changes.

- Process profiles use literal arguments, an empty environment, closed stdin
  and discarded stderr. Optional absolute local `cwd` defaults to the executable's
  directory. Windows requires a drive path and an EXE. Only approve trusted
  binaries, arguments and directories. A program can itself access files and
  the network or start descendants that survive cancellation. Avoid shells
  and interpreters. Results contain `kind: "process"`, `stdout` and `exitCode`
  (null for termination without an exit code).
- For a GET profile, use `{"kind":"get","url":"https://example.org/status","address":"93.184.216.34"}`
  with your own HTTPS hostname and its verified public IPv4 address. Update
  the pin if the service moves. The client uses no proxy, credentials from
  the editor, or redirects. Results contain `kind: "get"`, `status` and
  `body`, including for HTTP error statuses. Remote machine routes are unavailable.
- Four operations may run across the editor at once. Each has a five-second
  deadline and a 16 KiB stdout or response limit. Text uses UTF-8 with replacement.
  Failures return `{error}` with `denied` for missing or invalid approval,
  `busy` at capacity, `start` for setup or process I/O failure, `unreachable`
  for HTTP transport failure, `timeout` at the deadline or `limit` for excess output.

[All mod documentation](../mods/index.md)
