---
kind: entry
status: done
title: 'BL-25: the byte cap evicts rules into get_guide topics nothing triggers'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-25
**Task:** the 2200-byte cap evicts rules into `get_guide` topics nothing triggers — 7 of 10 guides (~46 KB) have no trigger at all
**Status:** done
**Phase:** 1
**Bug:** [[2026-08-16-cap-evicted-guidance-lands-in-guides-nothing-triggers]]
**Next:** DONE 2026-08-16, all three parts. Gate in 72f39849 (build fails if a topic is neither triggered nor declared pull-only with a reason; both directions checked; placeholder reasons rejected) + README rule 8 and the byte-cap section now name the second step. Wiring in 73ccb495: relevant_guide_topic() gained the call's RESULT (not input — input is moved into call() before the hint is computed). workspace-state <- workspace; tracker-conventions <- artifact/librarian on a docs/issues|docs/trackers path; symbol-navigation <- symbols/references/call_graph on a result that fits (that slot previously delivered nothing, since progressive-disclosure is gated on actual overflow). Undelivered corpus 47,343 -> 26,488 bytes. All three verified live. Four remain pull-only by decision with reasons in prompts::PULL_ONLY_GUIDE_TOPICS.

### BL-25 — the byte cap evicts rules into get_guide topics nothing triggers
**done** — 7 of 10 guides (~46 KB) had no trigger at all. *Re-checked 2026-10-01: the recurrence gate is `every_guide_topic_is_triggered_xor_declared_pull_only` (`src/server.rs`), with the no-longer-exists half in `pull_only_guide_topics_are_registered_with_real_reasons` (`src/prompts/mod.rs`); the earlier name was a deleted test (`docs/issues/archive/2026-10-01-prompts-readme-cites-a-guide-guard-test-that-was-deleted.md`, fix `a49c3c1e`, patch-id `df6a1d9366f51dc0772ae3eed613aeeae163cf63`). The 7-of-10 figure is a 2026-08-16 measurement and was not re-run.*

**Valid:** dated 2026-10-01
