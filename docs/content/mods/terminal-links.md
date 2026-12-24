---
title: "Terminal links"
description: "Match terminal output with manifest rules and run a standalone link handler."
---

Match terminal output with manifest rules and run a standalone link handler.

## Terminal links

Add `terminal.links` to the mod's requested permissions and its local grant.
A layout visits visible mod blocks in tree order, once per mod. Each mod can
declare up to 16 rules in `mod.json`. For example, these fields route Rust
diagnostics to a handler and suppress a particular URL.

```json
{
  "name": "Build links",
  "permissions": ["terminal.links"],
  "links": [
    { "kind": "file", "pattern": "\\.rs(:|#|$)" },
    { "kind": "url", "pattern": "^https://example\\.invalid/", "action": "handled" }
  ]
}
```

Patterns use Rust regex syntax against the original destination, including
OSC 8 destinations and file URIs. Rules run in declaration order. A static
`action` can return `"pass"` or `"handled"`. For rules without an action,
put a standalone `link.js` beside the view's `main.js`.

```js
/** @type {import("gpui-kit").HandleLink} */
export function handleLink({ target }) {
  if (target.kind === "file" && !target.verified) return "handled";
  return "pass";
}
```

The handler gets the original destination, zero-based rule index, target
and source terminal, machine, cwd, pane, tab and workspace. File targets
include the path, a canonical local path in `verified` when available, and
a nullable one-based anchor. A verified literal filename wins over a suffix
such as `:12:4`. Remote and UNC paths stay unverified.

Checking loads the module and checks its export without calling it. Each
click runs in a fresh background QuickJS context with a 20 ms deadline and
no imports or host commands. A failure appears in `link.js.error` and skips
the remaining rules of that mod. Passing continues to the next rule. If no
handler consumes the click, Jeg handles the allowed destination normally.

An OSC 8 destination of `jeg-terminal://local/12` previews live terminal 12
by selecting its existing workspace tab without requesting keyboard focus.
Use the source machine ID in place of `local` for remote projects. IDs are
session-local. Unknown addresses are ignored and plain terminal numbers
stay text.

[All mod documentation](../mods/index.md)
