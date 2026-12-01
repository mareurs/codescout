---
kind: entry
status: open
title: The map's render takes the channel's remaining budget instead of a fixed 500 characters
created: 2026-12-01
entry_kind: idea
log:
- '2026-12-01 open created codescout:648b7f33-a105-4903-aafc-63966f8241ed'
source: onboarding generated-map branch, task 6 review
status_since: 2026-12-01
when: next
---

**What exists today:** `render` in `src/map/mod.rs` holds the fixed `MAP_BUDGET` of 500 characters, kept for parity with `scripts/evals/onboarding-map-find-test/make_map.py` (plan ruling R8, `docs/superpowers/plans/2026-12-01-onboarding-generated-map.md`, "Execution notes"). The `Map` segment rides the persistent channel; a map that does not fit the channel's remaining budget overflows whole to the response block. No map was measured in the response channel; the 0 of 6 measured there was a one-line `scribe` pointer in the first `codescout box` output (`src/prompts/README.md` rule 11), a different text.

**What is missing:** in a linked worktree with long paths, the channel's remaining budget is smaller than 500 characters (ceiling about 439), so a 500-character map overflows to the response block. A map that drops its last rows to fit would stay in the channel the agent follows.

**Idea:** `render` takes the remaining budget as an argument and the existing drop order (project row, box rows from the end, memory rows from the end) does the rest. `make_map.py` takes the same argument, so the two keep agreeing.

**Done when:** a map rendered for a worktree path of 120 characters stays in the persistent channel, with a test on the budget argument.
