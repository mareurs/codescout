---
kind: entry
status: current
title: 'bg-wait-on-a-condition: wait on a condition'
anchors:
- docs/boxes/context-engineering/composition/files/2026-12-14-bg-wait-on-a-condition-wait-on-a-condition/bg-wait-on-a-condition.md sha256:f8bbb1b3cda06106c4d183320302eb565df4690b20098c46fdafbe784605a8fc
created: 2026-12-14
entry_kind: fragment
log:
- '2026-12-14 current created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-14 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
status_since: 2026-12-14
---

**Holds:** `timeout 600 sh -c 'until <test>; do sleep 5; done'`; `exited 0` and `exited 124`; run the test once by hand first.

**Part of:** [[2026-12-13-a-model-reads-a-tool-use-guide-after-a-tool-call-that-a]]

**Provides:** [[2026-12-14-the-prompt-teaches-how-to-wait-at-a-time-or-on-a-condition]]
