---
title: jegd and the protocol
description: Planned daemon, CLI, wire protocol, and storage for remote workspaces.
tags:
  - roadmap
  - planned
---

> [!info] Planned workspace protocol
> The existing Linux `jegd` and `ja` support [[mods/terminal-service|persistent terminals and Android access]].
> The broader workspace methods, message shapes and `jegctl` commands on
> this page are proposals.

## Transport

The plan uses async Rust services and a versioned, typed RPC contract. The
schema is authoritative. It does not borrow untyped strings from Zed actions.

- The first candidate is HTTP for request and response, plus WebSocket for
  multiplexed, ordered subscriptions. Remote connections use TLS.
- Messages are JSON first, so they are cheap to debug. Large payloads use
  binary substreams.
- QUIC or gRPC will be considered only after benchmarks show the need.

## Identifiers

Identifiers are opaque and stable: `WorkspaceId`, `DeviceId`, `PrincipalId`,
`ProjectId`, `BufferId`, `AgentId`, `RunId`, `TaskId`, `TerminalId`,
`ArtifactId`, `ModId`, `InstanceId`, `Revision`, `StreamId`,
`CapabilityGrant`, `RequestId`, and `EventCursor`. The protocol never exposes
raw filesystem paths as capabilities.

## Message envelope

```text
ClientHello {supported_versions, device_id, features, resume_cursors}
ServerHello {selected_version, daemon_id, server_epoch, limits, features}
Request     {id, method, workspace_id?, expected_revision?, idempotency_key?, params}
Response    {id, result | error}
Event       {stream_id, seq, epoch, revision?, type, payload}
Subscribe   {stream_id, after_cursor?}
Gap         {stream_id, oldest_available, snapshot_required}
Snapshot    {stream_id, through_cursor, revision, state}
```

### Delivery rules

- A snapshot and its cursor share an atomic boundary, so no event is lost
  between reading state and subscribing.
- Sequence numbers are scoped to a stream. There is no global ordering across
  daemons.
- The daemon replays events within its retention window. Past that window, the
  client fetches a snapshot.
- Clients drop duplicate events, reconnect with jitter, and reject events from
  a stale epoch.
- Queues, message sizes, concurrency, and replay are bounded. A client that
  falls behind is disconnected or must fetch a new snapshot.
- Approvals and other control messages take priority over high-volume
  terminal, log, and artifact data.
- A mutation is retried automatically only if it carries an idempotency key.
- Reconnecting does not authorize anything.

### Typed errors

`permission_denied`, `conflict`, `stale_revision`, `not_found`,
`resource_limit`, `unsupported_version`, `unavailable`, `canceled`.

## Initial RPC catalog

| Group | Methods |
| --- | --- |
| System and devices | `system.hello`, `system.health`, `devices.list`, `devices.pair`, `devices.revoke` |
| Workspaces | `workspaces.list`, `.create`, `.open`, `.rename`, `.archive`, `projects.attach`, `projects.detach` |
| Files | `files.list`, `.stat`, `.read`, `.write`, `search.query`, `search.cancel`, `fs.watch` |
| Git | `git.status`, `.diff`, `.log`, `.branches`, `.stage`, `.unstage`, `.commit`. Push comes later and requires consent. |
| Agents and runs | `agents.list`, `.create`, `.configure`, `runs.start`, `.steer`, `.cancel`, `.retry`, `.subscribe` |
| Approvals and tasks | `approvals.list`, `.resolve`, `tasks.list`, `.start`, `.cancel`, `.subscribe` |
| Terminals and artifacts | `terminals.open`, `.attach`, `.write`, `.resize`, `.close`, `artifacts.list`, `.read` |
| Layout and settings | `layout.get`, `.update`, `settings.get`, `.update` |
| Mods | `mods.list`, `.install`, `.enable`, `.disable`, `.grant`, `.revoke`, `.open`, `mod_state.subscribe` |
| Audit | `audit.query` (local authorized user only) |

## Storage

- SQLite with migrations, using WAL mode where it fits. Each workspace has its
  own revisions. The store holds run state, grants, device records, and an
  append-only log of critical events.
- Large binary artifacts are content-addressed, with reference counts and
  quotas.
- Approval and audit records that current state depends on are never pruned
  silently.
- External side effects, such as spawning a process or running Git, are
  reconciled after a crash. Event delivery is at-least-once with duplicate
  removal. An outcome that cannot be confirmed is marked uncertain. The daemon
  does not claim exactly-once execution.

## Planned CLI

```sh
jegd serve
jegctl status
jegctl pair
jegctl workspace add
jegctl workspace list
jegctl device revoke
jegctl doctor
jegctl logs
```

Safe upgrade, backup and export, and restore are also planned.

The Linux editor already installs and updates the terminal daemon as a
systemd user unit. It uses a private Unix socket by default. Mobile access
requires starting a separate listener and pairing a device. The broader
workspace service may add launchd and Windows support in the future.

See also [[roadmap/security|Security model]].
