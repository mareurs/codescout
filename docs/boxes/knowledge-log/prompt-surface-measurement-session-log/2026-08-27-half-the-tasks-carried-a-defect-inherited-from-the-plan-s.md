---
kind: entry
status: promoted
title: Half the tasks carried a defect inherited from the plan's own reference code
closed: 2026-12-17
created: 2026-08-27
entry_kind: friction
log:
- '2026-12-17 open -> promoted codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-44 — Half the tasks carried a defect inherited from the plan's own reference code

**Observed:** The `get-guide-section-grain` plan was written with full inline reference code
for all ten tasks — every test body, every implementation, exact values — on the reasoning
that an implementer transcribing complete code needs no design judgement.

**Got:** **Five of the ten tasks carried a defect inherited from that reference code**, none
caught by its author, all caught by task reviews:

| task | plan-mandated defect |
|---|---|
| 1 | `fence = !fence` bool toggle — desyncs on nested or mixed fences |
| 2 | no validation on `tool`/`action` identifiers — a stray space or extra dot yields a permanently inert declaration |
| 4 | `selector_key` returning `None` when a call has no `action` — makes tool-only shapes unmatchable |
| 8 | `assert!(guide.contains("get_guide"))` — defeated by the guide's own preamble text |
| 9 | Gate 5's `child_declares` clause — unconditionally `true`, so the assertion was `true \|\| …` |

A sixth was structural rather than in the code: the brief told the implementer that Gate 2
"replaces" an existing test that in fact asserted four things, three of them orthogonal.
The implementer declined to follow it and restored them. It was right.

The plan was *not* bad at what plans are for. Interfaces, ordering, test structure and the
producer/consumer contract across ten tasks were all correct — the pre-flight scan found
only two conflicts, both real, both cheap. What it was bad at is **edges**: the code had the
right shape and under-specified boundaries, and boundaries are exactly where these defects
live.

**Counterfactual:** the `plan-mandated` label in the task-reviewer rubric is what surfaced
all five. Without it a reviewer can reasonably reason "the implementer transcribed the brief
faithfully, so this is not their defect" and pass it — which is true and beside the point.
The rubric's line *"the plan's authorship does not grade its own work"* is doing real work,
not ceremony.

**Practice:** write a plan's inline code as **shape**, and expect the review loop to supply
correctness. Do not treat "the plan contains complete code" as evidence that a task is
mechanical — it changes who finds the defect, not whether one exists. Budget review
accordingly rather than downgrading the reviewer model on transcription-shaped tasks.

**Valid:** dated 2026-08-27

**Status:** open

**Promote-when:** a second multi-task plan reports a comparable plan-mandated defect rate.
Two datapoints would justify a line in `writing-plans` — its "No Placeholders" section
currently pushes toward complete inline code without noting that complete code is not
correct code.

**Index row:** | F-44 | Half the tasks carried a defect inherited from the plan's own reference code | open |

## Closed

**Promoted to:** [[2026-12-17-half-the-tasks-carried-a-defect-inherited-from-the-plan-s]]
