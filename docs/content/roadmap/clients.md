---
title: Clients and first-party mods
description: Planned desktop and mobile client experience, and the first-party mods that ship with them.
tags:
  - roadmap
  - planned
---

> [!info] Planned workspace clients
> Jeg for Android can already [[mods/terminal-service|connect to Linux terminals]]
> and edit files. It also includes a local shell and a GPUI/QuickJS preview.
> This page describes the broader workspace and mod experience under consideration.

## Desktop

Planned additions to native Jeg:

- A workspace switcher and a daemon status indicator
- A unified timeline for agents and tasks
- Adaptive panes
- Terminal and code review surfaces
- A marketplace and a permissions manager

Existing editor ergonomics and shortcuts stay. Jeg will not replace Zed's
editor and pane structure with a separate shell.

## Mobile

| Form factor | Layout |
| --- | --- |
| Phone | Bottom navigation with **Workspaces**, **Runs**, **Inbox**, and **Mods**. The workspace context stays the same across tabs. |
| Tablet | A navigation rail and split columns, with support for external keyboards, shortcuts, and pointers. |

Planned features:

- Contextual quick actions and search
- A file browser and editor
- Virtualized terminals
- Change review
- Artifact previews
- An adaptive workspace canvas for mods

The **run detail** view shows the run's status, its live transcript, tools,
logs, changed files, tests, and approvals, with controls to steer or cancel.
A push notification opens a specific run or approval after you authenticate.

The app always shows connection status and how old its data is. It never
shows a green status it cannot back up.

### Mobile stack (to be decided)

A spike will choose between two approaches:

- SwiftUI on iOS and Kotlin Compose on Android, sharing the Rust protocol and
  client logic through a narrow generated binding such as UniFFI
- A single cross-platform client built on native widgets, if maintaining two
  apps costs too much

Native rendering, stable accessibility, and input method support take priority
over running GPUI on mobile. The first platform depends on which devices and
toolchains are available. A platform will not be called tested until a real
build exists for it.

## Visual style

- Restrained native dark and light themes
- Dense, professional type
- Consistent semantic colors for success, warning, error, and needs-approval
- Layered surfaces with high contrast
- Subtle haptics and native gesture physics
- Polished empty, loading, offline, error, and conflict states

Jeg will not use decorative dashboards with fake KPIs. Accessibility
requirements:

- Focus restoration
- Large touch targets
- Dynamic text
- VoiceOver and TalkBack support
- Reduced motion

## First-party mods

| Mod | Purpose | Status |
| --- | --- | --- |
| Project Health | Workspace diagnostics. The current version stays compatible, and a scoped diagnostics view is planned. | Ships today (desktop). Extensions planned. |
| Agent Fleet | Live runs and an action queue | Planned |
| Run Graph | A native graph of task dependencies and artifacts | Planned |
| Diff Inspector | Review of changes and test output | Planned |
| Workspace Notebook | Scoped, persistent notes | Planned |
| SQL explorer, data profiler, scientific plots, dependency graph, visual workflow editor, experiment dashboard | Examples for testing SDK conformance | Later |
