---
title: Rendering and performance
description: Planned view IR primitives, off-main-thread mod execution, data-heavy views, animation, and performance targets.
tags:
  - roadmap
  - planned
  - mods
---

## Off the main thread

Each view runs its own QuickJS VM on a dedicated thread within the editor
process. A worker builds and validates an immutable tree. GPUI paints the
latest published tree while the next render is running. The worker has a
100 ms deadline per JavaScript call and a 256 KiB output cap.

A view runs one turn at a time. Repeated invalidations coalesce, and queued
pointer moves can replace older moves. Mods can reuse subtrees with `memo`
and virtualize either axis with fixed or variable item sizes. Lists can
reuse items by key and revision within the visible range plus overscan. See
[Native UI mods](../mods/quickjs-ui.md#reusing-unchanged-sections).

## Planned work

The remaining primitives and performance targets below are proposals.
Workers currently publish full snapshots. Profile serialization and
validation before adding a protocol for incremental diffs.

## IR primitives

| Group | Primitives |
| --- | --- |
| Layout and structure | Text, stack, flex, grid, divider |
| Controls | Button, text input, select, menus, tabs, toolbar, disclosure |
| Lists | Scroll, virtual list |
| Media | Image, icon |
| Data | Progress, table, canvas and path, graph, chart, plot and heatmap with typed data buffers |

Every primitive supports these requirements:

- Stable keyed identity
- Accessibility labels and roles
- Hit-testing and clipping
- Theme semantics
- RTL text
- Keyboard and focus handling

Before rendering, the host validates tree depth, node count, UTF-8 and size,
and that numbers are finite. It also prevents pathologically expensive
layouts.

## Data-heavy views

Large datasets use these techniques:

- Packed geometry and binary arrays
- Resource handles
- Level of detail
- Batching
- Spatial indices and culling
- Native pan and zoom transforms

A graph with 100,000 edges is not built from 100,000 GPUI elements. Data
arrives in chunks of bounded size, geometry is versioned, and resources are
freed on unmount. Screen and world coordinates are defined separately.

The reference fixture is a graph with 10,000 nodes and 100,000 edges.
Performance results will name the hardware they were measured on.

## Animation

- Spring and interpolated transitions
- Shared-element style navigation, where the platform supports it
- Sheets that follow gestures
- Agent cards that expand smoothly
- Progress indicators, and streamed text that keeps its scroll anchor

Animations run on the native clock and compositor. Scripts declare a target,
a duration, a spring or easing curve, and transforms or opacity. Scripts never
run once per frame. An animation can be interrupted or reversed without a
jump. Reduced-motion and battery settings are respected, and text layout is
never animated on every token.

## Performance targets

> [!note] These are targets, not measurements.

| Metric | Target |
| --- | --- |
| Frame time at 60 Hz | p95 ≤ 16.67 ms, p99 ≤ 33.3 ms, on named reference devices |
| Frame time at 120 Hz | Measured separately, against 8.33 ms |
| Mod work on the main thread | p95 ≤ 2 ms under a defined workload, with no synchronous I/O |
| Local press feedback | p95 ≤ 50 ms from input to visible response |

Benchmarks will also track:

- Dropped frames
- Network round-trip time
- Reconnect and snapshot time
- Peak memory and CPU
- Bytes per event
- Battery use
- Worker crashes

Each run is compared with a baseline that has mods disabled. Animation is not
called smooth until measurements show it.
