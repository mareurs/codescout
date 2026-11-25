---
kind: entry
status: open
title: 'A-52: Server instructions: the line "Subagents inherit these rules" contradicts law 6 and is removed'
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-52
**Date:** 2026-11-20
**Artifact:** `src/prompts/source.md` (server_instructions slice, line 3) and its snapshot `tests/fixtures/prompt_surfaces/server_instructions.md`
**Gap:** Line 3 said 'Subagents inherit these rules. Pass them on.' Law 6 of the same slice says 'Subagents see only your brief', and subagent-guidance.mjs:3-6 states that subagents do not get server_instructions (claude-code#29655). The first sentence is false and lets a controller skip the brief
**Move:** Delete line 3 (45 B). Law 6 already carries the instruction to pass the rules on. Snapshot regenerated with UPDATE_PROMPT_SNAPSHOTS=1; no other fixture changed. Commit d795c02cb
**Prediction:** The share of subagent briefs that name the guides to fetch and the Iron Laws does not fall after the deletion. Falsified if it falls, at N >= 10 with the generator model pinned
**Confidence:** medium for the contradiction (text plus hook comment); behaviour unmeasured (N=0)

## A-52 — Server instructions: the line "Subagents inherit these rules" contradicts law 6 and is removed

**Valid:** dated 2026-11-20

**Symptom:** the user asked for order in the prompt surface; no failing output was named. The audit read the always-on surfaces as a stranger (Reaction 1 of the Hamsa: compute the fault through the completeness lens, log the prediction, carry the unverified flag).

**Read-as-stranger gap (verified at the bytes this session):**

1. `source.md:3` says subagents inherit the rules; law 6 (`source.md:15-17`) says they see only the brief; `subagent-guidance.mjs:3-6` says they do not get server_instructions. Only the last two agree.
2. `managed → doc` (law 5) has no anchor inside the slice.
3. The SessionStart memory line lists 83 topics, 49 of them `research/*` (1,972 of 2,747 B); 40 names end in a date. Candidate move, not taken: show the non-research topics plus a count. It needs a plugin release and a cache update in four profiles.
4. No surface fires before work in a box; only CLAUDE.md "Boxes" names `codescout box`. Candidate move, not taken: a pointer in the hot view header (`hot-view.mjs:15`, pinned by `hot-view.test.mjs:8`).
5. `.codescout/system-prompt.md` "Project Rules" (1,382 of 3,937 B) holds maintainer rules and is injected into code-reading subagents. Not verified: only the hook header was read, not the injected text.

**Not called a defect:** the navigation quickref appears in three surfaces (server instructions, `system-prompt.md`, `project-activation-bootstrap`). Redundancy in a persona or guidance prompt may be load-bearing; the cut is a hypothesis for an A/B.

**Move taken:** delete `source.md` line 3. No `ONBOARDING_VERSION` bump: the server-instructions slice never needs one (`system-prompt.md` Project Rules).

**What ran:** `UPDATE_PROMPT_SNAPSHOTS=1 cargo test --lib prompt_surfaces` (5 passed); then 79 tests (`prompts::tests`, `prompt_surfaces`, `production_render`, the emission ceilings, `tool_surface_under_budget`) and `source_md_under_cap` (1 passed). The pre-commit checks passed.

**What did not run:** the full `./scripts/gate.sh`, and any behavioural eval. The shipped string is a new variant, so no earlier score transfers to it. Eval design: prompt-tdd, a brief-writing scenario with a subagent dispatch, the arm with line 3 against the arm without it, N >= 10, model pinned, response bound to score.

**Measurements added 2026-11-21 (`usage.db`, 2026-10-23 to 2026-11-21, `memory` calls with `action=read`; they narrow items 3 to 5 above):**

1. Item 4: subagents also receive `CLAUDE.md`. The marker "Contents of .../CLAUDE.md" occurs 2 times in each of 3 of 3 subagent transcripts of this session (its position was not checked). The 210 B Boxes line reaches them, so the gap is smaller than item 4 states.
2. Item 5: the injected text was read and acted on in `A-54`.
3. Item 3 (the `research/*` names): 49 research topics are on disk and 40 were read at least once (175 reads, 51 sessions). The other 30 topics: 28 read at least once (357 reads). Research names are 72% of the list bytes and 33% of the reads; per topic that is 3.6 reads against 11.9. Because 82% of the research topics were read, the long tail is used. The candidate move would hide names that agents did read.
4. Limits: the database holds 139 distinct topic names against 79 on disk (other roots, deleted topics), and a read that follows the list cannot be told from one that follows `CLAUDE.md` or a memory. What an agent loses when a name is absent is unmeasured. A variant that keeps only research names younger than N days is untested.
5. Item 3 is not recommended on this data. The memory topic `system-prompt` is read (5 reads, 5 sessions) and 3 of its claims match the code; the suspicion that it is stale is withdrawn.

**Outcome:** empty until evidence lands. Do not fill it by inspection.
