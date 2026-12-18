---
kind: entry
status: zombie
title: 'prompts: instruction_surfaces_share_no_unlisted_passage failed once with no change of mine, then passed'
created: 2026-12-13
entry_kind: bug
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-18 open -> zombie codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
severity: low
status_since: 2026-12-18
---

**Seen:** 2026-12-14, on the shared checkout, HEAD 2153aabc7 plus other sessions' uncommitted files. `cargo test --lib -- prompts::tests` gave 108 passed, 1 failed: `prompts::tests::instruction_surfaces_share_no_unlisted_passage`, panicked at `src/prompts/mod.rs:3942`. The panic text was not captured (my grep cut it). Three later runs of that test alone passed (1 passed, 0 failed), HEAD fe5c490b4, no change of mine in between.

**Known:** the session that owns the memory stubs (fe51138d) fixed two real failures of this test in 2153aabc7 shortly before. The test reads `.codescout/memories/*`, and a peer had uncommitted edits there at the time (`architecture.anchors.toml`, `onboarding.md`, `project-overview.md`, two new `*.metadata.toml`).

**Not known:** whether the one failure came from a peer's uncommitted memory edit read mid-run, from the test, or from a commit that landed between runs. I have no evidence for any of the three.

**Next:** if it fails again, capture the full panic text first. Without it this entry cannot be diagnosed; close it `dropped` after a few clean weeks.

**Triage 2026-12-18 (cleanup run 1):** zombie: no cause can be confirmed; the test now sits at src/prompts/mod.rs:3949 and later runs passed. A recurrence check, not a task.
