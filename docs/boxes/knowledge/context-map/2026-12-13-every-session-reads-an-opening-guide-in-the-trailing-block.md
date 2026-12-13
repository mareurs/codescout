---
kind: entry
status: current
title: Every session reads an opening guide, in the trailing block of its first tool response
created: 2026-12-13
entry_kind: surface
log:
- '2026-12-13 current created codescout:7b72cbf1-39c2-4d0c-844c-d4d81f0705a3'
reader: every session; a subagent; a conversation after a server restart
status_since: 2026-12-13
anchors:
- src/prompts/mod.rs#SESSION_OPENING_GUIDE sha256:9ba65c1d2f953a57021c0631d8763db031fe27b737a414fcdf95168b5011e379
- src/prompts/mod.rs#SUBAGENT_OPENING_BODY sha256:ac222559e8f006c614fa607ea4373d93515d16069d620bc87b1d35b6b7661727
- src/prompts/mod.rs#REMINDER_OPENING_BODY sha256:42eec10baceaf7e9d67cb6977def2194e4923ee932ed9ccfc3bedc26279e1eab
- src/tools/core/guide_emit.rs#guide_block sha256:7f3235e99cfc13b9fd2c5ce2744bbe4df7bdb330dddf19ecf3b2c0937dfe156f
- src/tools/core/guide_emit.rs#subagent_opener_block sha256:95036b4370eb518d27ae6d7b69a0726bab81a36d9a73a18d3b08987097ca6a76
- src/tools/core/guide_emit.rs#reminder_opener_block sha256:dbd4c88cb177429f65b833afbbae49ee98c280d7c95bf0dff7f475534f1cec31
---

**When:** on the first tool call of a session whose guide ledger does not hold `project-activation-bootstrap` (`emit_session_opener`, `src/engines/emitters.rs:59` at `HEAD`). A subagent gets the short body, the first call after a server restart gets the reminder, every other caller gets the whole guide. All three stamp the same ledger key, so an explicit `get_guide("project-activation-bootstrap")` is unaffected.
**Fed by:** `SESSION_OPENING_GUIDE` (`src/prompts/mod.rs:740`) names the topic; `guide_block` (`src/tools/core/guide_emit.rs:131`) wraps its body in an `auto-injected get_guide(...)` marker; `SUBAGENT_OPENING_BODY` (`:744`) and `REMINDER_OPENING_BODY` (`:751`) hold the other two bodies, wrapped by `subagent_opener_block` (`guide_emit.rs:148`) and `reminder_opener_block` (`:165`). The marker prefix is read by transcript parsers: `tests/test_census_guide_deliveries.py::test_markers_match_the_emitter`.
**Holds / Must not hold:** the whole body holds the memory and box pointers and the verify-at-the-bytes rule; the subagent body is one short orientation and the reminder names the first step and the recon rule. Must not change the marker prefix without the census test, and must not make the subagent body longer than a subagent should read at every spawn.
