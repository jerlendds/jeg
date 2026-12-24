---
title: Roadmap
tagline: Planned workspace features.
description: Existing foundations and plans for Jeg as an Agent Work Environment.
tags:
  - roadmap
  - planned
---

> [!info] Roadmap
> Names, schemas and commands in these proposals may change. For current
> features, see [[mods/index|Native UI mods]] and
> [[mods/terminal-service|persistent terminals and Android access]].

## Where Jeg is going

The plan is to turn Jeg into a native, extensible, self-hostable **Agent Work
Environment** (AWE). The goal is a workflow like this:

1. Start agent work on a desktop.
2. Leave the machine.
3. Open the same workspace from a phone or tablet. Inspect and edit files,
   review changes, answer approvals, use terminals, and manage agents.
4. Return to the desktop. The work continues without interruption.

Jeg must stay useful without proprietary cloud services. Execution stays on
machines you control.

## What exists today

The roadmap builds on what Jeg already ships. It extends that work and does
not replace it:

- A patch stack on a pinned Zed release, with its own user data, usage metrics
  and diagnostic uploads disabled, and updates from Jeg's own release feed.
- [[mods/index|Native UI mods]]: synchronous JavaScript in an in-process QuickJS
  VM that renders GPUI elements in dock, tab, split, and modal views. It
  includes local, ID-keyed permission grants and the bundled **Project Health**
  mod.

The [Marketplace](../marketplace.md) lists public GitHub repositories. A signed
registry is planned. The Android client includes a terminal, file editor and
GPUI/QuickJS preview.

## Planned areas

| Area | Page | Status |
| --- | --- | --- |
| How the system fits together | [[roadmap/architecture\|Target architecture]] | Planned |
| `jegd` daemon, `jegctl`, and the wire protocol | [[roadmap/jegd\|jegd and the protocol]] | Linux terminal and mobile protocols available |
| Pairing, authorization, sandboxing, approvals, and audit | [[roadmap/security\|Security model]] | Android pairing and revocation available |
| Durable workspaces, the file API, Git, and Zed interop | [[roadmap/workspaces\|Workspaces and files]] | Planned |
| Agent adapters, runs, approvals, and tasks | [[roadmap/agents\|Agent runtime]] | Planned |
| Mods that run on desktop and mobile | [[roadmap/portable-mods\|Portable mods]] | Planned |
| View IR primitives, performance, and animation | [[roadmap/rendering\|Rendering and performance]] | Planned |
| Desktop and mobile clients, and first-party mods | [[roadmap/clients\|Clients and first-party mods]] | Android terminal and editor available |
| Signed registry, SDK CLI, and paid tiers | [[roadmap/marketplace\|Marketplace and SDK]] | Planned |
| Ordered delivery and exit criteria | [[roadmap/milestones\|Milestones]] | Planned |

## Principles

- **One workspace, many clients.** Clients render locally. Jeg will not stream
  a remote desktop or wrap a chat window for mobile.
- **Self-hosting comes first.** Optional services such as relay, push
  notifications, the registry, and billing are not in the execution or
  authorization path.
- **Jeg advertises only delivered features.** Pages move out of this section
  when their feature ships and is tested. Each will record what it was tested
  on.
- **No silent telemetry.** The current privacy commitments still apply.
