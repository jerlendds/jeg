---
title: Security model
description: Planned pairing, authorization, isolation, approvals, secrets, and audit for jegd.
tags:
  - roadmap
  - planned
  - security
---

> [!warning] Planned permissions
> The current [[mods/terminal-service|Android connection]] uses pinned TLS
> and revocable device credentials. Pairing grants account-wide terminal
> and file access. The finer restrictions below are proposals. Today's
> [[mods/index|native UI mods]] run in a resource-limited in-process VM.

## Threats considered

- A stolen phone
- A malicious mod or a compromised registry
- A malicious repository, or path and terminal escapes
- A hostile network, or a replayed approval
- Untrusted agent output
- Resource exhaustion
- A privileged daemon or a compromised worker
- A stale offline client

## Connectivity and pairing

- The daemon runs unprivileged and binds to private interfaces by default.
  Prefer a private VPN, an SSH tunnel, or TLS. Jeg will not turn off SSH
  host-key checks.
- Pairing uses a QR code or deep link. It carries the daemon identity, the
  endpoint, and a short-lived, single-use secret, and you confirm the pairing
  on the trusted host. Pairing attempts are rate-limited, replays are
  rejected, and secrets are never logged.
- The client pins the daemon's host key or certificate. A documented process
  covers rotation and re-pairing.
- Each device has its own identity and time-limited, revocable sessions. Its
  keys are kept in the OS keychain or keystore.

## Authorization

- The first version has a single owner, with scoped identities for devices and
  mods. Roles, teams, and per-workspace access lists come only after their
  isolation has been verified.
- User authorization, mod capability grants, and process sandboxing are
  separate layers.
- Every operation resolves the principal, workspace, resource, and action. The
  daemon checks the grant again when the operation runs, including after an
  async callback. It never trusts a workspace ID, mod ID, path, or grant that a
  client sends.
- Revoking a grant invalidates its subscriptions, tasks, and active sessions,
  as policy defines.

## Files and paths

- Project paths are opened relative to a directory handle. Traversal, symlink
  escapes, races, and archive extraction escapes are rejected. A defined rule
  will cover symlinks inside allowed roots.
- Writes are atomic and include revision or hash preconditions. A write never
  silently overwrites a concurrent change.
- Permission to edit files never grants an unrestricted shell.

## Execution and isolation

- Agents run under explicit **run profiles**. A profile sets writable roots,
  network policy, allowed executables, CPU, memory, PID, disk, and time limits,
  and references to secrets.
- Jeg claims sandboxing only where the OS enforces it. On Linux, the options
  under evaluation are namespaces, cgroups, seccomp, read-only mounts, and no
  ambient credentials. Containers add defense in depth but are not full
  isolation.
- On hosts without isolation, untrusted mod execution is off by default. The
  docs will list the limits on Windows and macOS.
- The system terminal is a separate feature that you authorize explicitly. It
  has nothing to do with mod execution. Unsafe control sequences are handled.
  Clipboard access, file transfer, and title changes are subject to policy.
- Mods have no direct network access by default. When outbound access is
  enabled, it goes through a broker that knows about SSRF attacks and applies
  domain policy and size limits. The broker blocks private, link-local, and
  cloud metadata addresses unless you authorize them.

## Approvals

Each approval contains:

- A canonical digest of the operation
- Its parameters and resource
- A risk category and an expiry
- The run ID and revision

An approval authorizes only that exact operation. If the approval is stale or
used twice, the operation fails. The host UI asks you to confirm destructive
actions and privilege escalation.

Agent output, repository instructions, mods, and terminal text never satisfy
an approval.

## Secrets

Secrets are references, which the daemon resolves through a provider broker.
They never appear in:

- UI snapshots or logs
- Push notifications
- Mod state
- Crash reports
- Marketplace metadata

Jeg redacts secrets in command arguments and output where it can. Arbitrary
task output may still contain secrets.

## Audit and recovery

- Dangerous operations and grant changes are audited. Each record holds the
  principal, target, time, outcome, and request ID, but never the secret
  payload. Retention, export, and deletion will be defined. There is no silent
  telemetry.
- Recovery tools are planned: a recovery mode, a way to revoke every device, a
  switch to disable the endpoint, and a safe-mode launch without third-party
  mods.

## Optional relay and push

A hosted relay may be added later. If it is, it must carry end-to-end
authenticated, encrypted sessions between client and daemon. The relay can
authenticate connections, but that does not authorize workspace operations.
Push payloads contain only opaque identifiers and generic categories. The
client fetches the details after you unlock the app.
