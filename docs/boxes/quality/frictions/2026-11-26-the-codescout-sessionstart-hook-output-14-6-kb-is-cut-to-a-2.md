---
kind: entry
status: inbox
title: The codescout SessionStart hook output (14.6 KB) is cut to a 2.3 KB persisted-output preview, so the model gets only the start of it
tags:
- codescout-companion
- context-pollution
- truncation
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
session: 9e5f6732-9d0f-44f4-b520-802d438dc2c4
severity: med
status_since: 2026-11-26
tool: SessionStart hook
---

**What happened:** In session e3d5a776 after the compaction, the SessionStart:compact hook of codescout-companion printed 14,656 bytes of stdout. The model-visible record (`hook_additional_context`) holds a `<persisted-output>` block that says "Output too large (13.9KB)" and keeps a 2,270-char preview. My own session today shows the same: 13.8 KB saved to a file, 2 KB preview inline, with the memory list and the bootstrap instruction in the preview and the rest in a file the model must go and read.

**Why it matters:** the buddy plugin hit the same wall on 2026-09-01 (hook stdout over the inline cap is replaced by a preview with no handle) and fixed it with a spill file plus an explicit pointer (`reload.py` INLINE_CAP). The companion hook has no such pointer, so what the model sees depends on what happens to be in the first 2 KB.

**Unverified:** what the full 14.6 KB holds beyond the parts I saw (memory list, bootstrap line, skills line, index state, hot view); which of it a session needs.

**Worth keeping:** put the load-bearing lines first, or shrink the output under the cap; do not rely on the tail.
