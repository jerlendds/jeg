---
title: "Settings, themes and updates"
description: "Configure fonts, windows and worktrees, and inspect the Jeg updater."
---

Configure fonts, windows and worktrees, and inspect the Jeg updater.

## Personal settings

Use Jeg’s configuration directory for these files. The guide names below
describe the equivalent controls. Only `layouts` is also read as a settings
alias. Existing personal files stay in place.

| Guide | Where to configure it in Jeg |
| --- | --- |
| `layouts.<name>.<option>` | Settings → Look writes `layout_options.<name>.<option>`. Each native value wins over its guide counterpart. An omitted choice falls back to the guide value, then the declared default. |
| `font`, `font_size`, `font_weight` | Use `buffer_font_family`, `buffer_font_size`, `buffer_font_weight` for editors and `terminal.font_family`, `terminal.font_size`, `terminal.font_weight` for terminals. `font_weight_bold` is layout-only. |
| `ui_font`, `zoom` | Set `ui_font_family` and `ui_font_size`. The three `app.zoom_*` actions adjust UI font size. Whole-app scaling of layout pixels is unsupported. |
| `theme`, `appearance`, `colors` | Use a native `theme` name or an object with `light`, `dark` and `mode` (`system`, `light` or `dark`). Set `theme_overrides` by theme name using native color keys. |
| `terminal_line_height`, `terminal_scroll_speed`, `font_ligatures` | Use `terminal.line_height`, `terminal.scroll_multiplier` and `terminal.font_features.liga`. Guide `terminal_cell_width` and `terminal_rtl` are unsupported. |
| `sounds` and alerts | Mod events use opt-in `done`, `blocked`, `system`, `attention` and `badge` switches in `alerts.json`. Custom sound paths are unsupported. Native agents use `agent.play_sound_when_agent_done` and `agent.notify_when_agent_waiting`. |
| `updates` | For automatic updates set `auto_update` to true and `jeg_notify_only` to false. For notify mode set both to true. For manual checks set `auto_update` to false. Editor updates use Jeg releases or `JEG_UPDATE_FEED`. |
| `worktrees.directory`, `core`, `wsl` | Use `git.worktree_directory` for worktrees. The guide’s core and WSL selectors are unsupported. |

Fresh settings omit telemetry. Jeg disables metrics and diagnostic uploads
even when an imported file requests them.

## Theme and fonts

Put these fields on a layout's root. They apply to the whole app while the
layout is active, and win over `settings.json`:

```json
{ "id": "workspace", "type": "row",
  "theme": { "light": "paper", "dark": "ink" },
  "colors": { "accent": "#a7b4c6" },
  "font": "Geist Mono", "font_fallbacks": ["JetBrains Mono"],
  "font_size": 15, "font_weight": 400, "font_weight_bold": 700,
  "ui_font": "Geist", "children": [] }
```

- `theme` is an installed theme's name, or one name for each appearance. A pair
  follows `theme.mode` in `settings.json`: `light`, `dark`, or `system`.
- `colors` overrides colors in every theme the layout shows.
- `font` is for editors and terminals, and `ui_font` for the interface.
  `font_fallbacks` and `ui_font_fallbacks` are tried in order if the font isn't
  installed. If none is, the font from `settings.json` stays.
- `font_weight_bold` is the weight of bold terminal text.

The theme picker and the light/dark toggle win over the layout. If the layout
sets a theme, a pick is remembered for that layout until you edit its `theme`
or reset it. Otherwise the pick goes to `settings.json`. Zoom applies on top of
the layout's `font_size`.

Put `.ttf` and `.otf` files in `fonts/`, or in an approved mod's `fonts/`
folder. They load at startup and when the layout's look changes.

## Portable themes

Jeg desktop and Android share two bundled themes, **Jeg Dark** and **Jeg
Light**, and the same 39 color names. On desktop, open the command palette
and run **theme selector: toggle**. On Android, use **⋮ → Appearance** in
the terminal, the editor's palette button or **Theme** in the preview.

| Names | Used for |
| --- | --- |
| `background`, `canvas`, `chrome` | Editors and terminals, the area behind them, side panels and bars |
| `surface`, `popover`, `raised`, `hover`, `selected`, `selection` | Other fills |
| `border`, `input` | Lines |
| `foreground`, `muted`, `dim`, `accent`, `accent_foreground` | Text |
| `solid`, `solid_foreground` | A primary button |
| `working`, `blocked`, `done`, `idle`, `unknown` | Agent status |
| `ansi0` to `ansi15` | Terminal colors |

Native fields such as `panel.background` and `terminal.foreground` work too.
The more specific field wins when a short name sets several fields. For
example, set `foreground` for all text, then `terminal.foreground` to give the
terminal a different color. Overrides of `input`, `accent_foreground`, the
button colors and the status colors reach layouts, QuickJS and mobile controls.

To add a compact theme named **Ink**, save this as `themes/Ink.json` in the
desktop config directory. Use **Import JSON theme** to load the same file
on Android. Alternatively, open it in the mobile editor and tap **Apply
theme** to copy the current text to the phone.

```json
{ "background": "#101020", "foreground": "#e0e0f0", "selection": "#334466",
  "cursor": "#ffcc66",
  "ansi": ["#1c1c2c", "#e06c75", "#98c379", "#e5c07b", "#61afef", "#c678dd", "#56b6c2", "#abb2bf",
           "#5c6370", "#e88388", "#a9d08e", "#ecd08f", "#7fbff5", "#d19ae6", "#74c7d1", "#ffffff"],
  "colors": { "accent": "#ffcc66" } }
```

`background`, `foreground`, `selection`, the optional `cursor` and all 16
`ansi` entries use `#rrggbb`. The provider derives the appearance, panel fills,
syntax colors and status colors. The optional `colors` overrides also accept
`#rrggbbaa` with alpha last. Both formats allow comments and trailing commas.
Zed theme families keep their named light and dark variants. Omitted native
colors use the desktop defaults for that appearance.

Each device watches its own theme files. In desktop `settings.json` or in
`$HOME/appearance.json` in the phone's local shell, select a single theme
with `"theme": "Ink"` or choose a light/dark pair.

```json
{ "theme": { "mode": "system", "light": "Jeg Light", "dark": "Ink" } }
```

In a QuickJS view, import `theme` and `snapshot` from `"jeg"`. Call
`theme()` in `render` to read the active colors. `snapshot("theme")` includes
`name`, `appearance` and `colors`. Desktop mods declare `settings.read`.
Desktop layout and settings overrides stay on the desktop.

## Window

These fields also go on the root, except `window_drag`:

- `"titlebar": "none"` hides the title bar. It stays if no visible node has
  `window_drag`, because the window couldn't be moved. `"native"` shows the
  title bar even if `settings.json` hides it.
- `"window_drag": true` on any node lets you drag it to move the window and
  double-click it to maximize. A control in a mod opts out with
  `.on_mouse_down("left", () => {}).stop_propagation()`.
- `"traffic_lights": [12, 14]` places the macOS window buttons while the title
  bar is hidden. Leave room for them.
- `"window_blur": true` blurs what is behind the window on macOS, Windows, and
  Wayland compositors that support it. Give `background`, `canvas`, or `chrome`
  an alpha to see it. On X11, those colors become opaque instead.

On Windows and Linux, show the system's window buttons with a block:

```json
{ "id": "buttons", "type": "block", "window_drag": true,
  "size": { "px": 34 }, "content": { "slot": "window_controls" } }
```

The block is empty where the system draws the buttons itself.

## Files, Changes and worktrees

This layout places native panels beside the editor and reserves space for a
read-only preview. It reuses the workspace’s project, selection and Git store.

```json
{
  "title": "Repository review",
  "root": {
    "id": "review",
    "type": "row",
    "dividers": true,
    "children": [
      { "id": "files", "type": "block", "panel_mode": "compact",
        "content": { "panel": "ProjectPanel" }, "size": { "px": 240 } },
      { "id": "editor", "type": "block", "content": { "tab": "active" } },
      { "id": "git", "type": "column", "size": { "px": 360 }, "children": [
        { "id": "changes", "type": "block", "panel_mode": "bare",
          "content": { "panel": "GitPanel" } },
        { "id": "review-tools", "type": "block", "content": { "slot": "worktrees" } }
      ] }
    ]
  }
}
```

Use `panel_mode` on Files or Changes blocks. `normal` keeps the stock controls.
`compact` reduces tree indentation and hides the Git tabs and commit footer.
`bare` also omits sticky folder headers, indent guides and the Changes header.
For panel visibility controlled by the current space, replace the two panel
selectors with `{"slot":"space-files"}` and `{"slot":"space-changes"}` and
set `optional: true` on each block. A panel can occupy one visible block at a time.

Expand folders in Files as usual. After ten seconds without a native scan,
visible blocks check expanded local directories for added or removed names
and ask the local Git store to refresh status. Remote roots use the native
project transport. Hidden blocks stop scheduling checks.

**Preview** snapshots the selected file, including unsaved buffer text.
**Diff** shows the active repository’s tracked changes against HEAD. Both
snapshots are read-only and limited to 4 MiB. Click again to refresh.
The header shows the current branch, tracking counts when available and
whether the repository has changes.

**Worktrees** opens the native picker. Choose an existing checkout or type
a name such as `feature/search`. The default `git.worktree_directory` is
`../worktrees`. A repository named `app` places that checkout under
`../worktrees/app/feature/search/app` on the repository’s machine.
**New worktree + terminal** creates a generated-name checkout from the current
branch and starts a shell there after creation succeeds. **Terminal** opens a
session in the current workspace. Removing a checkout requires confirmation.
If Git refuses a dirty removal, cancel to keep the changes. Force deletion
requires explicit confirmation, including when using the modifier shortcut.

## Jeg updates

With `features.read`, read `features.updates` for the installed editor version
(`current`), preferred `mode`, installation type, whether the editor can query a
Jeg feed (`feed`), and native updater `status`. The target `version` and fractional
download `progress` may be null. `waiting` is true when the title bar offers an
available release or a restart. The snapshot is null if the updater is absent.
Mods cannot approve an install, restart the editor, or change the feed.
`service` is null because the local terminal protocol has no managed upgrade
that preserves running terminals.

Set `auto_update` to false for manual checks only. With background checks
enabled, set `jeg_notify_only` to true to wait for a download click. The
default is automatic installation on eligible bundles. Use **Check for Updates**
to check manually and **View Release Notes Locally** for the current version.

[All mod documentation](../mods/index.md)
