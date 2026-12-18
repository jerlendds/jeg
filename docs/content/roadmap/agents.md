---
title: Agent runtime
description: Planned provider-neutral agent adapters, run lifecycle, approvals, and task orchestration.
tags:
  - roadmap
  - planned
---

> [!warning] Not yet implemented
> Jeg has no agent runtime of its own yet. The adapters, run states, and
> surfaces on this page are **planned**.

## Adapters

Adapters are provider-neutral:

- The first adapters are one real agent backend and a deterministic test
  adapter.
- External CLI agents, model APIs, local models, and the upstream Agent Client
  Protocol (ACP) follow once each interface is verified.
- CLI-only adapters run in PTY mode and are labeled as lacking structured
  capabilities. Jeg will not treat colored terminal output as a structured
  protocol.

## Objects

| Object | Meaning |
| --- | --- |
| `AgentProfile` | An adapter, a model, and a run policy. |
| `Conversation` | The message history for an agent. |
| `Run` | One execution: workspace or worktree, profile, task, and parent and child IDs. |
| `Step`, `ToolCall` | Ordered actions inside a run. |
| `Approval` | A request for permission bound to an exact operation. See [[roadmap/security#approvals\|Approvals]]. |
| `Artifact` | Output that a run produced. |
| `ProcessLease` | A supervised process owned by a run. |

## Run lifecycle

```text
queued -> starting -> running <-> waiting_approval | waiting_input
                         -> completed | failed | canceled | interrupted
```

- Canceling a run first requests a cooperative stop. After a timeout it
  escalates and reaps the process group. The final state always reflects what
  happened.
- Each run has a durable event stream. It records messages, partial text, tool
  calls and results, status changes, errors, artifacts, and usage when the
  provider reports it.
- Streaming tokens are batched for the UI, in order.
- Usage and cost are never invented. Jeg converts usage into cost only with the
  provider's published tariff.

## Inbox and control

- An inbox groups runs that need input, need approval, failed, or completed.
- You can steer or pause a run when its adapter supports it. A retry gets a
  new attempt ID. Concurrency limits and per-run budgets apply.
- Every device can see when a person has stepped in.

## Task graphs (later)

Later, tasks can form a DAG workflow, with:

- Validation that the graph has no cycles
- Typed input and output artifacts
- Explicit dependency conditions
- Bounded parallelism
- Cancellation that propagates through the graph
- Retry policies and manual gates

There will be no endless autonomous retry loops. A general orchestration
language waits until the single-run lifecycle is solid.

## First-party surfaces

- Run Inspector
- Agent Fleet board
- Approval queue
- Timeline
- Task graph
- Project Health
- Diff reviewer

Statuses come from the backend, and errors say what you can do next. Simulated
data appears only in test or preview mode, and it is labeled.
