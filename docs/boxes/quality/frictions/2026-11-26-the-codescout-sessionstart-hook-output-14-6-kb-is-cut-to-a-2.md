---
kind: entry
status: fixed-verified
title: The codescout SessionStart hook output (14.6 KB) is cut to a 2.3 KB persisted-output preview, so the model gets only the start of it
tags:
- codescout-companion
- context-pollution
- truncation
closed: 2026-11-28
created: 2026-11-26
entry_kind: friction
friction_kind: other
log:
- '2026-11-26 inbox created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
- '2026-11-28 inbox -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: 9e5f6732-9d0f-44f4-b520-802d438dc2c4
severity: med
status_since: 2026-11-28
tool: SessionStart hook
---

**What happened:** In session e3d5a776 after the compaction, the SessionStart:compact hook of codescout-companion printed 14,656 bytes of stdout. The model-visible record (`hook_additional_context`) holds a `<persisted-output>` block that says "Output too large (13.9KB)" and keeps a 2,270-char preview. My own session today shows the same: 13.8 KB saved to a file, 2 KB preview inline, with the memory list and the bootstrap instruction in the preview and the rest in a file the model must go and read.

**Why it matters:** the buddy plugin hit the same wall on 2026-09-01 (hook stdout over the inline cap is replaced by a preview with no handle) and fixed it with a spill file plus an explicit pointer (`reload.py` INLINE_CAP). The companion hook has no such pointer, so what the model sees depends on what happens to be in the first 2 KB.

**Verified later in the session:** the full text of the compact event is 14,260 chars; the model sees the first 2,270. The compaction-specific block starts at char 13,292 (`POST-COMPACT: Context was just compacted. Call workspace(post_compact=true) as your FIRST action ...`) and the `CODESCOUT RULES (compression-resilient reminder)` block at 13,699, so the truncation cuts exactly the part written for compaction. In session e3d5a776 the model did not read the saved file and made no workspace(post_compact=true) call afterwards (its first calls were a Read of the buddy payload and a read_file).
**Fix direction:** put the POST-COMPACT and rules blocks first on source=compact, and shrink the hot view; or spill the tail to a file with an explicit pointer as buddy does.

**Worth keeping:** put the load-bearing lines first, or shrink the output under the cap; do not rely on the tail.

**Fix landed for the compact block (not yet verified live):** claude-plugins:c39b164 (patch-id 2a9815f6d020) — POST-COMPACT now leads the payload on compact; session-start.test.sh has a failing-first test for the position. Not changed: the CODESCOUT RULES block still ends the payload (it repeats the Iron Laws of the MCP server instructions, so its loss is cheap), and the 14 KB size itself (hot view, memory list) is untouched. Verify after release: the first call after a compaction should be workspace(post_compact=true).

## Closed

Fixed in the sibling repo claude-plugins (main): c39b164 puts the POST-COMPACT block first on compact, and 20f96f5 caps the hot view at 6000 bytes with a pointer to the views it left out.
