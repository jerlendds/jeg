---
title: Workspaces and files
description: Planned durable workspaces, remote file API, Git review, and Zed interop.
tags:
  - roadmap
  - planned
---

> [!warning] Not yet implemented
> Durable remote workspaces and the file API are **planned**. Today a Jeg
> workspace is a Jeg window, and remote projects use Zed's upstream SSH remote
> development.

## Workspaces

A planned **Workspace** is a durable container. It holds projects, runs,
terminals, views, artifacts, layouts, and policy. It is not the same thing as a
Jeg window. A **Project** points to repository roots and isolated worktrees.

The first version supports multiple workspaces, with one remote daemon per
connection. A combined view of several daemons comes later.

## File API

- Paginated directory listings
- Conditional, bounded reads
- Metadata and previews for binary files
- Ranged streaming
- Writes checked against a version
- Streaming search, with cancellation and debounce
- Project scanning that respects ignore rules, limits, and permissions
- Atomic writes, plus drafts for undo and recovery

The mobile editor will offer text selection, undo, syntax highlighting, file
navigation, search, and diff review. Full remote LSP support is deferred unless
the pinned upstream bridge makes it practical.

## Zed interop

Upstream Zed already has a headless remote server over SSH. The plan is to
reuse it as an adapter. Jeg will not fork its private protocol or start a
second language server for the same project. These scenarios must be
validated first:

1. The desktop opens a project managed by `jegd` through the upstream remote
   workflow.
2. The desktop's project watcher sees file changes made from mobile.
3. Unsaved desktop edits stay safe, and you see a conflict when a newer
   external version exists.
4. Each diagnostic comes from the authoritative workspace or is labeled as
   coming from the desktop bridge. Diagnostics are never guessed.
5. Concurrent edits produce revision conflicts and an explicit merge, never
   last-write-wins. Live collaborative editing would reuse upstream
   collaboration or a proven OT or CRDT design.

## Persistence

- Daemon-owned jobs and terminals keep running after every client disconnects.
  The desktop does not need to stay open.
- The docs will state what survives a daemon restart and what survives a host
  reboot.
- Persistent PTYs are reattached when a client reconnects. After a daemon
  crash, sessions that cannot be recovered are marked as such.
- Child processes are reconciled to prevent orphaned or duplicate jobs.

## Git and review

- Git operations use an explicit repository context, isolated worktrees, safe
  argument arrays, and bounded diffs.
- Nothing commits, pushes, or deletes branches automatically unless you have
  authorized that exact policy.
- Review covers more than an agent's summary: the file tree, a unified diff,
  per-hunk actions where supported, conflict reasoning, tests, and artifacts.
