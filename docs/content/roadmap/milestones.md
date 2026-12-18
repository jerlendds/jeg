---
title: Milestones
description: Planned delivery order for the Agent Work Environment, with exit criteria and the verification plan.
tags:
  - roadmap
  - planned
---

> [!warning] Not yet implemented
> No milestone below is complete. This page will record each milestone's
> results as it lands: the commands run, the tests that passed, and the known
> gaps.

Work ships in small, reviewable vertical slices. Each slice includes its
migrations, API changelog, tests, docs, known limitations, and a rollback
plan. The main build stays working throughout. Milestones M0 through M2 come
first. The registry, cloud services, and payments wait.

| Milestone | Scope | Exit criteria |
| --- | --- | --- |
| **M0**: Baseline, ADRs, and threat model | Inventory of source and build workflows at the pin, and a map of the integration points with Zed's SSH, project, buffer, and agent modules. Options for extracting the runtime, distribution constraints, a dependency and license audit, and a baseline run of patch replay and the editor build. | A baseline report with exact commands and results. No architecture that assumes code which does not exist. |
| **M1**: Persistent daemon and a protocol ready for mobile | `jegd` and the CLI, local transport, SQLite migrations, workspace registration, the typed API, and event replay. Also file list, read, and write with revisions, a task supervisor, pairing, and remote TLS or private connectivity. | Register a temporary project and authenticate a second client. Start a task, disconnect, and reconnect. Output arrives in order and the final state is accurate. Invalid tokens and stale writes are rejected. |
| **M2**: Real desktop and mobile workflow | The desktop bridge and a first mobile client: a workspace list, file browsing and editing, task output, an approval inbox, and cancel. One real agent adapter and Git diff review. Tested on real devices with network interruptions. | Start an agent task from mobile and watch progress on the desktop. Approve from a third device and review the changed files. Interrupt and reconnect without duplicate execution or unsafe buffer overwrites. |
| **M3**: Portable mod SDK | Extracted IR and host module schema, the GPUI adapter, a mobile renderer, an isolated daemon worker, event generations, grants, bounded tasks, and the lifecycle. | Install Project Health or Agent Fleet once on the daemon. It opens independently on desktop and phone, its state syncs, and unloading it revokes access. |
| **M4**: UX and native primitives | Adaptive navigation, list virtualization, keyboard, input methods, and accessibility. Data buffers, graphs, native animation, and layout sync with device overrides. | A benchmark and a device usability report with real timings. Malicious IR is rejected and stale callbacks fail. |
| **M5**: Trustworthy marketplace | Signed registry, install, update, rollback, and uninstall. The developer CLI, the publisher and grant UI, compatibility checks, a security test corpus, reporting, and a kill switch. Mobile distribution waits on a policy review. | Publish to a local registry and install on compatible clients. Tampered and privilege-escalating packages are rejected, and a bad version rolls back. Mods get no arbitrary native access on mobile. |
| **M6**: Professional product | Onboarding, resilient pairing, and backups. Optional privacy-preserving relay and push, richer workflows, a billing abstraction, and accessibility. Packaging and upgrade tests. | An end-to-end pilot with a feature matrix, reproducible setup, upgrade and recovery, and consent flows. No metrics are claimed without measurement. |

## Verification plan

### Automated tests

- **Protocol:** version negotiation, malformed frames, sequence gaps, replay
  and duplicate removal, retention, backpressure, and client crashes.
- **Authorization:** token expiry, revocation, the wrong workspace or
  principal, replayed pairing, unauthorized subscriptions, and authorization
  rechecked during async work.
- **Files:** path traversal, symlink races, zip slip, malformed binary data,
  quota escapes, two writers at once, a dirty desktop buffer against a mobile
  write, and recovery drafts.
- **Processes:** cancel and timeout, worker crashes, bounded output, daemon
  restarts, orphan reconciliation, and uncertain idempotent retries. PTY
  resize and reconnect, and hostile escape sequences.
- **Approvals:** expiry, operations that change after approval, duplicate
  approvals, and concurrent devices. Agent text never authorizes anything.
- **Mods:** infinite loops, memory and stack exhaustion, oversized IPC,
  invalid trees, reused generations, spoofed permissions, cross-mod handles,
  denied network access, leaked credentials, and timer cleanup.
- **Packages:** tampering, publisher mismatch, rollback metadata, revocation,
  changed grants, and failed installs.
- **Rendering:** IR conformance between GPUI and mobile, keyboard, focus, and
  input methods, preserved scroll position, and snapshot fuzzing. The
  10,000-node graph benchmark, a realistic agent stream on two or more
  devices, a lossy or slow network, and low-memory mobile devices.
- **Regressions:** no telemetry, and no required cloud or marketplace in
  self-hosted mode.

### CI

- `cargo fmt`, `clippy`, and tests for daemon crates that build on their own
  test against a deterministic fake agent and temporary repositories.
- Schema generation must be reproducible. CI also runs SDK lint, build, and
  tests, golden fixtures for the protocol, and renderer compatibility checks.
- Existing repository checks continue: `bash -n`, `git diff --check`, fresh
  patch replay, and `./dev/build.sh --strict`.
- CI reports patch replay separately from native builds on each platform, and
  simulator results separately from hardware results.
- Dependency, security, and license scans run, along with provenance, SBOM,
  reproducible packages, and backup migration tests.

### Manual release scenario

1. Install the daemon on a separate host, create a repository workspace, and
   pair a phone.
2. Start a real agent from the desktop, close the desktop, and watch the run
   on the phone.
3. Inspect and resolve an approval, then review the real diff. Edit a guarded
   file and view a test artifact.
4. Install a signed demo mod, open it on both clients, and change shared
   state. Use local animation and graph gestures.
5. Drop the network mid-stream and reconnect. Confirm that no mutation
   repeats, the snapshot restores, and drafts survive.
6. Revoke the mod and the phone while they are active. Confirm that the
   revoked identity makes no further reads or writes.
7. Reconnect the desktop. Confirm daemon ownership, the run state, and intact
   editor buffers. Export workspace metadata and restore it in a clean
   environment.
