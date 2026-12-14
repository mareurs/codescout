---
kind: entry
status: current
title: Every session reads an opening guide, in the trailing block of its first tool response
anchors:
- src/prompts/mod.rs#SESSION_OPENING_GUIDE sha256:9ba65c1d2f953a57021c0631d8763db031fe27b737a414fcdf95168b5011e379
- src/prompts/mod.rs#SUBAGENT_OPENING_BODY sha256:b068a7324cf6cc2bfd42ac1726a224640dabd1de7ca67d1fffaa91f9374ff00a
- src/prompts/mod.rs#REMINDER_OPENING_BODY sha256:ca53c9a19ee01dc9e74b9ecd0df8b1ba040105559cde5422e234dac7723a06fb
- src/tools/core/guide_emit.rs#guide_block sha256:7f3235e99cfc13b9fd2c5ce2744bbe4df7bdb330dddf19ecf3b2c0937dfe156f
- src/tools/core/guide_emit.rs#subagent_opener_block sha256:cd9f665048d31084cfa030a770f06fed19b8d302d18f84782aaddbbfb0a2d7e1
- src/tools/core/guide_emit.rs#reminder_opener_block sha256:dbd4c88cb177429f65b833afbbae49ee98c280d7c95bf0dff7f475534f1cec31
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
- '2026-12-13 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-14 edited:ships codescout:5096a360-12a5-4ffd-b225-3ed00704000f'
reader: every session; a subagent; a conversation after a server restart
ships: all
status_since: 2026-12-13
---

**When:** on the first tool call of a session whose guide ledger does not hold `project-activation-bootstrap` (`emit_session_opener`, `src/engines/emitters.rs`). A subagent gets the short body, the first call after a server restart gets the reminder, every other caller gets the whole guide. All three stamp the same ledger key, so an explicit `get_guide("project-activation-bootstrap")` is unaffected.
**Fed by:** `SESSION_OPENING_GUIDE` (`src/prompts/mod.rs`) names the topic; `guide_block` (`src/tools/core/guide_emit.rs`) wraps its body in an `auto-injected get_guide(...)` marker; `SUBAGENT_OPENING_BODY` and `REMINDER_OPENING_BODY` hold the other two bodies, each read once from the file `build.rs` assembled (`assembled!`, in a `LazyLock`), wrapped by `subagent_opener_block` (`guide_emit.rs`) and `reminder_opener_block`. The marker prefix is read by transcript parsers: `tests/test_census_guide_deliveries.py::test_markers_match_the_emitter`.
**Holds / Must not hold:** the whole body holds the memory and box pointers and the verify-at-the-bytes rule; the subagent body is one short orientation and the reminder names the first step and the recon rule. Must not change the marker prefix without the census test, and must not make the subagent body longer than a subagent should read at every spawn.

## Reaffirmed

2026-12-13: Reread after 9b8f267fa: the opener bodies became LazyLock<String> statics stripped of @seg lines once; subagent_opener_block wraps SUBAGENT_OPENING_BODY.as_str() unchanged and the shipped bytes equal the files without marker lines, so the wrapped block and the 700 B cap test are unchanged. Line numbers refreshed.
