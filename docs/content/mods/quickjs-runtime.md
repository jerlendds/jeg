---
title: "QuickJS modules and jobs"
description: "Load local modules, schedule work, cancel callbacks and understand per-view resource limits."
---

Load local modules, schedule work, cancel callbacks and understand per-view resource limits.

The modules `gpui-kit` and `gpui-base` describe native elements.
`jeg` exposes permission-checked app data and commands. See the
[TypeScript declarations](https://github.com/jerlendds/jeg/blob/main/overlay/crates/zed/src/mods/api/jeg-mods.d.ts)
for the API surface. Import helpers with static relative specifiers such as
`./lib/counter.js`. Specifiers must stay inside the mod directory and cannot
pass through symlinks. The import graph is capped at 32 local modules,
128 import resolutions, 128 KiB per file, and 512 KiB total. Each copy
evaluates the same source snapshot in a separate VM; module variables are
not shared between copies. Dynamic imports, top-level await, Node modules,
and bytecode are not supported.

## Execution and memory

A view runs on a worker with a 100 ms JavaScript deadline per call. A standalone terminal link handler gets 20 ms. The runtime allows 64 queued microtasks per drain and limits serialized UI output to 256 KiB.

The fixed 8 MiB heap limit has been removed. Each active JavaScript runtime can grow by up to half the available memory
reported at its last check. Jeg checks at the start of a callback at most
once per second per runtime and accounts for reported cgroup limits.
Jeg also bounds stack, execution time, output size, and live instances.
Script callbacks are scoped to their instance and render generation. There are
no unrestricted filesystem, network, subprocess, or worker APIs and no JavaScript global
timers. These checks limit the host API; the in-process VM is not an OS sandbox for a marketplace. Only
approve local code you trust.

## Jobs and view lifetime

Schedule work from `init`, a click, or another job. `cx.task(callback)` runs
on a later turn; `cx.after(ms, callback)` waits for a whole number of
milliseconds between 0 and 60,000. Both wait at least 16 ms. A copy can
have up to eight outstanding jobs; use `cx.cancel(id)` to cancel one.

```js
init(_props, cx) {
  this.ticks = 0;
  const tick = next => {
    if (next.visible) {
      this.ticks++;
      next.notify();
    }
    next.after(1000, tick);
  };
  cx.task(tick);
}
```

Hidden tabs, the closed dock, and covered overlays stay mounted. Jobs can
read `cx.visible` to skip unnecessary work. Initialization runs before the
copy is shown, so check visibility in the job rather than in `init`.
Each ordinary job gets a fresh context, which expires when that callback returns,
even if it returns a promise. Do not hold it across `await`; put work that
needs a host context in a job callback. There are no global timers.
Submit host commands during the synchronous part of a click or a job. The corresponding grant is still required.

For a loop that survives an `await`, start a task from init, an event or a
job. Its callback starts after the current callback returns. Only the task
context stays valid across awaits.

```js
init(_props, cx) {
  this.listener = cx.spawn(async task => {
    for (;;) {
      const { command, args } = await task.nextCommand();
      this.last = { command, args };
      task.notify();
    }
  });
}
```

Each copy supports eight spawned tasks. Each task can have one pending
command wait. Waiters run in registration order without polling.
`await task.sleep(ms)` uses the same timer limits and job slots as `cx.after`.
Timers continue while hidden. Hidden copies receive no new key commands.
Completion, `cx.cancel(id)`, reload and close remove the task’s waiter and
timers. Pending task waits stay suspended and late notifications do nothing.
Cancellation cannot interrupt unrelated promises, so check `task.cancelled`
after awaiting one before changing state. Checks skip spawned callbacks and
return zero from `cx.spawn`.

Jeg can probe initialization and the initial render without starting host
jobs. In that mode `cx.checking` is true. Removal, reload and quit cancel
regular jobs before calling the optional `close(cx)` hook. That hook can
await a `cx.sleep(ms)` started before its first `await`; cleanup is best
effort with a 100 ms budget. It cannot run commands or schedule regular jobs.
Revoked approval or removed required files stop the runtime without running
cleanup.

[All mod documentation](../mods/index.md)
