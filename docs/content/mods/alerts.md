---
title: "Alerts and feedback"
description: "Show attributed notifications and open local feedback drafts."
---

Show attributed notifications and open local feedback drafts.

## Alerts and feedback

With `notifications.show`, call `run("notification.show", { message: "Saved" })`
from a click or job. For a structured toast, provide a title, body or both.
The only registered button is **Open diagnostics**. It also requires
`diagnostics.open`, which Jeg checks again on click.

```js
run("notification.show", {
  title: "Build blocked",
  body: "Fix the errors to continue.",
  icon: "warning",
  level: "error",
  timeoutMs: 8000,
  event: "blocked",
  eventId: "build-42-blocked",
  action: "diagnostics.open"
});
```

Titles allow 120 UTF-8 bytes and bodies 512. Levels are `info`, `warning`
and `error`. Icons are `check`, `bell` and `warning`. The timeout is
1–30 seconds in milliseconds and defaults to 5000. Each mod has one
toast per workspace. Give each `done` or `blocked` event a distinct ID
(up to 96 bytes). Jeg remembers the last 128 IDs per mod and workspace.
Call `run("notification.show", { eventId: "build-42-blocked", acknowledged: true })`
to clear that event. Replaying an acknowledged ID stays quiet.

To opt in, save `alerts.json` beside `mod-permissions.json`. For example,
this plays both sounds and uses the single-line renderer in the `review`
layout. Other layouts use a title above the body.

```json
{
  "done": true,
  "blocked": true,
  "system": false,
  "attention": false,
  "badge": false,
  "compactLayouts": ["review"]
}
```

All switches default to off. Missing or invalid preferences use the native
toast alone. Only background events can play a sound, request window
attention, show a status bar count and macOS Dock badge, or copy the toast
text to an OS notification. OS delivery is best effort. The in-app toast
remains available even when the OS suppresses notifications. Focusing
the window clears its badges and requests OS notification removal.

With `feedback.open`, `run("feedback.open")` opens a blank local editor.
Choose, paste or drop up to three PNG screenshots (5 MiB each, at most
8192 pixels per side and 12 megapixels). Review previews and remove any
sensitive images. Copy the draft text or individual screenshots manually
to share them. The mod receives no draft or image data. Jeg collects no
terminal output and sends nothing from this composer.

`await commands.call("privacy.status")` needs no additional grant. Its
success value always has `usageMetrics: false` and `diagnosticUploads: false`.
These settings cannot be enabled through mods.

[All mod documentation](../mods/index.md)
