---
kind: entry
status: dropped
title: 'SRI-15: Wire the eight unannotated guides into section-grain `get_guide`'
closed: 2026-12-17
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 open -> dropped codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**Old id:** SRI-15
**Notes:** RE-SCOPED 2026-09-01 by measurement, which refuted this task's own 'annotation only, no code change' framing. A section carrying serves: must be <=2500 B (MAX_DECLARED_SECTION_BYTES, src/prompts/guide_index.rs), enforced by a build-failing test whose message says to decompose at ###. Measured with a fence-aware splitter: librarian.md 18 sections / 0 over cap (which is WHY it could be annotated); tracker-conventions.md 15 sections / 5 over cap / 39,106 B. So the biggest lever is the one guide where a third of sections cannot be declared without decomposition first - not independent facts. SPLIT: T-15a = annotate everything already under cap (all of error-handling, progressive-disclosure, project-activation-bootstrap, symbol-navigation, untrusted-content; 6/7 iron-laws-detail, 10/11 librarian-runtime, 8/9 workspace-state, 10/15 tracker-conventions) - ready, build-safe, no judgement. T-15b = the 5 over-cap tracker-conventions sections, which IS the 'really six topics' authoring judgement [[2026-11-22-guide-topics-are-atomic-nodes-in-a-graph-nobody-modelled-63]] says needs re-costing; do not let 15a drift into it. Acceptance for both: serves: shapes must be real tool.action identifiers (parse_shape accepts a valid shape that can never match, and the section then silently stops being delivered), and re-measure delivered bytes rather than asserting.
**Status:** open
**Task:** Annotate tracker-conventions.md (and the other 7 unwired guides) with serves: markers so section-grain get_guide reaches them

## SRI-15 — Wire the eight unannotated guides into section-grain `get_guide`

**Status:** open — **RE-SCOPED 2026-09-01 by measurement, and the measurement refutes this
entry's own framing.** Split into T-15a (cheap, ready) and T-15b (authoring, needs a decision).
**Valid:** dated 2026-09-01

**Why:** the section-grain mechanism **shipped 2026-08-27** ([[2026-11-22-guide-topics-are-atomic-nodes-in-a-graph-nobody-modelled-63]] Phase 1) and
its biggest consumer is unwired. Measured 2026-09-01:

```
for f in src/prompts/guides/*.md; do printf "%s serves | %s words | %s\n" \
  "$(grep -c '<!-- serves:' "$f")" "$(wc -w < "$f")" "$f"; done
```

`librarian.md` — **13** annotations at 3,097 words. `tracker-conventions.md` — **0** at
**5,829 words**, the largest guide in the corpus and the one that auto-injects on the first
`artifact` call of *any* session. Eight of ten guides have zero.

### The constraint this entry originally missed — a hard 2,500 B cap

A section that carries a `serves:` declaration must be **≤ 2,500 bytes**
(`MAX_DECLARED_SECTION_BYTES`, `src/prompts/guide_index.rs`), enforced by a test that fails the
build and whose message says *"Decompose it at `###` and move the declaration onto the child
sections. A slice this large is the failure this feature exists to fix."*

So *"annotation only, no code change"* — this entry's original claim, and the reason it was
ranked as the cheapest lever — **is true of most of the corpus and false of the guide that
matters most.** Measured per guide with a fence-aware splitter mirroring
`guide_index.rs::split_sections` (a naive `^## ` split is wrong here: three earlier
measurements were wrong because a fence line inside `tracker-conventions` matched it):

| guide | sections | over 2,500 B | total | annotatable today |
|---|---:|---:|---:|---|
| `librarian.md` | 18 | **0** | 23,137 B | already done (13) |
| `error-handling.md` | 3 | 0 | 1,857 B | all |
| `progressive-disclosure.md` | 5 | 0 | 5,669 B | all |
| `project-activation-bootstrap.md` | 5 | 0 | 2,594 B | all |
| `symbol-navigation.md` | 3 | 0 | 3,145 B | all |
| `untrusted-content.md` | 5 | 0 | 5,317 B | all |
| `iron-laws-detail.md` | 7 | 1 | 12,007 B | 6 of 7 |
| `librarian-runtime.md` | 11 | 1 | 10,944 B | 10 of 11 |
| `workspace-state.md` | 9 | 1 | 10,355 B | 8 of 9 |
| **`tracker-conventions.md`** | 15 | **5** | **39,106 B** | 10 of 15 |

**Note the tension the table exposes and this entry asserted away:** `librarian.md` is
annotated *because* all 18 of its sections already fit the cap. `tracker-conventions.md` is the
biggest lever *and* the only guide where a third of the sections cannot carry a declaration
without being decomposed first. Those are not independent facts — the guide is unannotated
partly because it is the hard one.

### T-15a — BLOCKED on `selector_key`; the "easy half" label was wrong in three ways

**Status: blocked. Do not attempt as written.** Scouted 2026-09-01 before annotating anything;
every clause of the original scoping was refuted. Superseded text kept below for the record.

> ~~Annotate the sections that already fit: **all** of `error-handling`, `progressive-disclosure`,
> `project-activation-bootstrap`, `symbol-navigation`, `untrusted-content`; and the
> under-cap sections of `iron-laws-detail` (6/7), `librarian-runtime` (10/11), `workspace-state`
> (8/9), `tracker-conventions` (10/15). Pure annotation, build-safe, independent of both Phase 2
> blockers on [[2026-11-22-guide-topics-are-atomic-nodes-in-a-graph-nobody-modelled-63]].~~

**1. "Pure annotation" — the unit is the TOPIC, not the section.** Gate 5
(`every_section_of_a_declaring_topic_is_reachable`) obliges every section of a topic once any
one of them declares. So the four topics holding an over-cap section cannot be partially
annotated at all, and the per-topic counts above describe a partition the gate forbids.

**2. "Build-safe" — inverted. It would REMOVE delivery.** `Shape::matches`
(`src/prompts/guide_index.rs:179`) opens `let Some(sel) = sel else { return false }`,
deliberately — *"do not turn it into a wildcard"*. Only five tools in the registry override
`selector_key` (the librarian family via `adapter.rs`, plus `create_file`, `edit_file`,
`memory`). **Every** tool routing to `progressive-disclosure` (nine), `symbol-navigation`
(three) and `workspace-state` (one) returns `None`; `project-activation-bootstrap` has no
`relevant_guide_topic` at all — it is the session-opening special case. Annotating any of them
replaces whole-guide delivery with the preamble alone. Reproduced in the delivered bytes.

**3. "Ready now" — four of the nine topics are inert targets.** `error-handling`,
`untrusted-content`, `iron-laws-detail` and `librarian-runtime` are in
`PULL_ONLY_GUIDE_TOPICS`, and `GetGuide` serves `topic_body()` without consulting the index, so
declarations there change nothing either way.

**What is left of T-15a: nothing annotatable.** `tracker-conventions` is the only topic that is
both triggered and selector-bearing, and it is the five-over-cap one — i.e. **T-15b**, the half
that was deferred. The easy half was empty.

**The real prerequisite** is implementing `selector_key` on the tools that trigger these topics
(~13 tools, via `crate::tools::core::types::action_selector_key`). That is a behavioural change,
not an annotation pass, and it is unscoped — treat it as a new SRI-N rather than as part of this
one.

**Gate now refuses the bad configuration.** `b769277b` adds Gate 7
(`every_declaring_topic_has_a_live_route_to_a_declared_section`), which fails with the mechanism
and remedy named. Note its live population is **one file** — `grep -l 'serves:'
src/prompts/guides/*.md` returns only `librarian.md` (verified 2026-09-01, independently by
`codescout-b7`) — so the gate is cheap to hold but thinly exercised: a bug in the declaring path
has almost nothing testing it, and a second declaring member would be a deliberate act rather
than something the corpus supplies.

**Also corrected here:** the claim that this would be "a silent regression passing all six
gates" was wrong. Mutating three topics separately showed three of four already have a guard —
`symbol-navigation` via `a_non_declaring_topic_is_byte_identical_to_today`,
`project-activation-bootstrap` via `session_opening_guide_never_declares_sections`,
`workspace-state` incidentally via Gate 3. Only `progressive-disclosure` had nothing but a
re-pointable fixture assertion. See `reconnaissance-patterns:R-158`.

**Cross-cutting lesson:** `reconnaissance-patterns:R-157` — a work-split is two claims, and the
"easy half" label is the one that tells you not to check.

### T-15b — the five over-cap `tracker-conventions` sections

These need decomposition at `###` before they can be declared, which is **exactly** the
*"`tracker-conventions` is really six topics"* item that bug explicitly labels an authoring
judgement needing re-costing. Do not let T-15a drift into this. It wants a deliberate decision
about how that guide is organised, not a mechanical split to satisfy a byte cap — and a bad
split here is worse than no annotation, because a section boundary is what a future reader
inherits.

**Acceptance (both parts):** each annotated section names the tool call(s) it serves; the
`serves:` shapes must be real `tool.action` identifiers, because `parse_shape` accepts a
syntactically valid shape that can never match a live call and the section then silently stops
being delivered — the exact failure this feature exists to prevent. And the delivered-bytes
figure must be **re-measured** afterwards rather than asserted: the mechanism can be wired
correctly and still deliver everything if the keys do not match real call names.

## Closed

Swept 2026-12-17. Superseded by the segment-and-box move: src/prompts/guides/*.md hold @seg markers and no serves lines, and the text with its serves declarations moved to docs/boxes/context-engineering/composition/files/ (348b55430, 3fab9d06f). The premise of eight unannotated guides is gone.
