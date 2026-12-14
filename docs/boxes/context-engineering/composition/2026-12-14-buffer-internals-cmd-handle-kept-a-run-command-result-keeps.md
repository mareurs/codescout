---
kind: entry
status: current
title: 'buffer-internals-cmd-handle-kept: a run_command result keeps its handle'
anchors:
- docs/boxes/context-engineering/composition/files/2026-12-14-buffer-internals-cmd-handle-kept-a-run-command-result-keeps/buffer-internals-cmd-handle-kept.md sha256:83c9aff5d83fab71f1d083ed3a4414b8f5b11652b2106fe95b258045275252d2
created: 2026-12-14
entry_kind: fragment
log:
- '2026-12-14 current created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-14 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
status_since: 2026-12-14
---

**Holds:** A `run_command` result keeps `@cmd_*`; a clipped envelope; `@tool_*` for the rest; `@file_*` and `@ack_*` as sibling kinds.

**Part of:** [[2026-12-13-a-model-reads-a-tool-use-guide-after-a-tool-call-that-a]]

**Provides:** [[2026-12-14-the-prompt-says-how-a-buffer-is-paged-and-kept]]
