---
title: Marketplace and SDK
description: Planned signed mod registry, SDK CLI, install and update flow, and commercial tiers.
tags:
  - roadmap
  - planned
  - mods
---

The [Marketplace](../marketplace.md) lists community mods by GitHub topic.
Anyone can tag a repository. Inspect the source and
[[mods/getting-started#install-a-local-mod|installation instructions]] before using a mod.
The signed registry, SDK CLI and managed installs described below are planned.

## Registry

The registry starts as a signed static package index with artifact hosting.
Authenticated publishing and search come later, when needed.

A catalog entry lists:

- The publisher and their verification status
- Version and digest
- Compatibility, license, and permissions
- Screenshots and changelog
- A source link, if provided
- Distribution mode and moderation status

The catalog will not show invented ratings or download counts.

## SDK CLI

```text
init · dev · validate · test · package · sign · publish · inspect
```

Packages bundle JavaScript modules and assets with a deterministic package
manifest, in an archive of bounded size. The development workflow includes:

- Hot reload
- Structured logs
- A way to inspect the render IR and capability use

The developer docs will include a from-scratch sample based on Project Health,
and a large-dataset sample with benchmarks.

## Supply chain

- The client verifies the publisher and registry signatures and the content
  digest.
- Signed metadata with versions and expiry prevents rollback and freeze
  attacks. The trust model will document offline behavior.
- The registry uses an established TUF-style update framework instead of
  custom cryptography, including key rotation and revocation.
- Uploads are rejected if they contain:
  - Path traversal or absolute paths
  - Symlinks or duplicate paths
  - Compression bombs or oversized files
  - Native executables where they are forbidden
- Installs are atomic, into a content-addressed store, and the last known good
  version is kept for rollback. Dependencies are locked to digests. The first
  version does not allow dependencies between mods.

A signature proves where a package came from and that it is intact. It is
**not** a security review.

## Install, update, and trust

- You review permissions before installing or updating a mod. You choose the
  scope, workspace or device. Grants stay visible, and you can uninstall a mod
  or use a kill switch.
- No script runs while you preview a package's metadata.
- Untrusted packages run in separate, OS-restricted workers where the host
  supports them. A crash or timeout kills only that worker. Quotas apply per
  mod, installation, and workspace. Workers inherit no environment, file
  handles, filesystem or network access, or subprocesses. The broker checks
  every request.
- An install has an explicit target: the **daemon workspace** for shared
  remote views, or the **device** for local legacy mods. The marketplace shows
  which mods work on desktop and on mobile.
- You can pin versions and turn off automatic updates. First-party and
  third-party publishers are marked differently.
- Moderation covers reports, a reviewer workflow, provenance, publisher
  suspension, and emergency revocation. Offline installs see a revocation only
  after they reconnect. Jeg will say so instead of claiming instant removal.

## Commercial tiers (proposed)

> [!note] There are no prices, billing, or checkout yet. Real payments wait
> for a separate decision, along with platform payment rules, tax, licensing,
> and a review of the license obligations inherited from Zed.

| Tier | Proposed contents |
| --- | --- |
| Core | Self-hosted daemon, workspace access, local mods, and the open SDK where licensing permits. |
| Pro | Managed relay and push, encrypted backup and sync, premium first-party workflows, and optional hosted workspaces. |
| Team | Managed identity and device policies, workspace roles, deployment, and audit controls. |
| Marketplace | Free and paid mods, with signed receipts, purchase restore, refunds and revocation, and an offline grace period. |

A permission grant and a paid entitlement are separate things. Your code and
data never depend on an active subscription. Data export and self-hosted
access stay available after a subscription ends.
