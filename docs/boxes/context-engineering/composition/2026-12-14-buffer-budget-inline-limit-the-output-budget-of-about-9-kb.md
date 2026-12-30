---
kind: entry
status: current
title: 'buffer-budget-inline-limit: the output budget of about 9 KB'
anchors:
- docs/boxes/context-engineering/composition/files/2026-12-14-buffer-budget-inline-limit-the-output-budget-of-about-9-kb/buffer-budget-inline-limit.md sha256:7f151976f55399a29b2f7027a0f178417577eea478590aeb168e7c9ff04b9aeb
created: 2026-12-14
entry_kind: fragment
log:
- '2026-12-14 current created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-14 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-30 current confirmed codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
status_since: 2026-12-30
---

**Holds:** The `## Output budgets` heading and its `serves:` line; results over about 9 KB go to a `@tool_*` buffer; the summary is about 2 KB, and for a shell read of source it is the first page.

**Part of:** [[2026-12-13-a-model-reads-a-tool-use-guide-after-a-tool-call-that-a]]

**Provides:** [[2026-12-14-the-prompt-says-that-a-handle-replaces-a-result-over-the]]

## Reaffirmed

2026-12-30: The text now says that a long shell read of source gets its first page (`1d8b035dd`, `496ffa7b0`). The budget and the 2 KB summary of all other output are the same.
