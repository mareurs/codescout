---
kind: entry
status: current
title: 'subagent-without-activate-follows-main: a subagent that never activates keeps the root of its first call'
anchors:
- docs/boxes/context-engineering/composition/files/2026-12-14-subagent-without-activate-follows-main-a-subagent-that-never/subagent-without-activate-follows-main.md sha256:fafcbef3051441dd41e605853db645349a7ed6027a11ddf6217edba211aedf53
created: 2026-12-14
entry_kind: fragment
log:
- '2026-12-14 current created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-14 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-27 edited:title codescout:ad5e0942-a8e5-49f6-b478-80972e2b1e72'
- '2026-12-27 current confirmed codescout:ad5e0942-a8e5-49f6-b478-80972e2b1e72'
status_since: 2026-12-27
---

**Holds:** A subagent that never activates keeps the root of its first call: the project of the main agent at that moment; in OpenCode, of its parent.

**Part of:** [[2026-12-13-a-model-reads-a-tool-use-guide-after-a-tool-call-that-a]]

**Provides:** [[2026-12-14-the-prompt-teaches-how-a-subagent-activates-and-what-it]]

## Reaffirmed

2026-12-27: The text says the root of the first call, as the server now stores it (Agent::set_principal_root in CodeScoutServer::keep_first_root).
