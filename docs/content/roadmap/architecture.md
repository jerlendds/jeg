---
title: Target architecture
description: Planned layout of jegd, desktop and mobile clients, and optional services.
tags:
  - roadmap
  - planned
---

> [!warning] Not yet implemented
> This page describes a **proposed** architecture. None of these components
> exist yet. Crate names and boundaries are subject to change.

## Overview

```text
Desktop Jeg (GPUI)          iOS / Android native UI
   |     |                     |       |
   | Zed project bridge        | local rendering / gestures
   |     |                     |       |
   +-----+---- authenticated Jeg protocol ----+
                                              |
                 +----------------------------v-----------------+
                 |                    jegd                      |
                 | device auth / capabilities / API / event hub |
                 | workspaces / files / agents / tasks / git    |
                 | PTYs / approvals / artifacts / mod sessions  |
                 | durable state / job supervision / audit      |
                 +--------+---------------+---------------+-----+
                          |               |               |
                   project roots    agent adapters    mod workers
                   Zed remote       process groups    isolated
                   integration      / sandboxes       runtimes
                          |
                 user-controlled host

Optional services: signed mod registry, rendezvous/relay,
billing/entitlements, push notifications (minimal data).
```

The first daemon will target Linux and run as a user service on your own
workstation or VM. Desktop and mobile clients are **peers**: neither one
remote-controls the other. A workspace survives after every client
disconnects.

## Who owns what

| Component | Owns |
| --- | --- |
| `jegd` | Canonical task and run state, project membership, remote file revisions, terminal leases, approvals, durable job metadata, artifact references, and authorization. |
| Zed (desktop) | Editor state, unsaved local buffers, LSP integration, and upstream SSH behavior, until an explicit integration moves ownership. |
| Client | Ephemeral view state, focus, scroll, gestures, local drafts, cached sensitive data, and device preferences. |
| Synced layout | Semantic panels and tabs. Device-specific overrides are stored separately. Layouts never store GPUI entities or absolute coordinates. |
| Mod runtime | Mod instances. Grants decide what each instance can reach. |
| Registry | Package distribution only. It does not authorize execution. |
| Optional cloud | Connectivity, updates, and commerce. Self-hosted mode works without it. |

## Proposed source layout

The plan calls for a Rust workspace beside the generated `zed/` checkout. It
would not depend on that checkout:

| Path | Purpose |
| --- | --- |
| `jegd`, `jegctl` | The daemon and its CLI. |
| `jeg-protocol`, `jeg-client` | Schema and transport-neutral client logic. |
| `jeg-domain`, `jeg-store` | Domain state machine and durable storage. |
| `jeg-auth`, `jeg-workspace`, `jeg-runner` | Authorization, safe paths, and process supervision. |
| `jeg-agents` | Agent adapters and event normalization. |
| `jeg-mod-schema`, `jeg-mod-runtime`, `jeg-mod-worker` | View IR, execution, and IPC. |
| `jeg-registry` | Registry server and client, when the scope justifies it. |
| `sdk/` | Generated TypeScript declarations, mod tooling, and fixtures. |
| `apps/mobile/` | Native mobile clients, kept out of Zed's build scripts. |

The desktop bridge and rendering changes stay in `overlay/` and `patches/`, as
they do today. Code starts as modules and becomes a crate only when it can be
built and tested on its own. The docs must say exactly how the prepared Zed
workspace uses shared crates without breaking clean patch replay.

## Decisions still open

These need architecture decision records (ADRs) before implementation:

- The boundary between the daemon and Zed's existing remote server
- Transport choice
- Extension isolation
- Mobile UI strategy

See [[roadmap/milestones|Milestones]] for when each is due.
