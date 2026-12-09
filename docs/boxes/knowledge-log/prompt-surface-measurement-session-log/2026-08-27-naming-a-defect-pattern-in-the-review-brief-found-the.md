---
kind: entry
status: done
title: Naming a defect pattern in the review brief found the instance per-task reviews could not
closed: 2026-08-27
created: 2026-08-27
entry_kind: win
status_since: 2026-08-27
archived: 2026-12-01
---

## W-28 — Naming a defect pattern in the review brief found the instance per-task reviews could not

**Observed:** Three separate assertions in one branch turned out to be incapable of failing
— a fixture whose alphabetical order coincided with document order; a
`contains("get_guide")` guard defeated by the guide's own preamble text; and a success
check blind to the `RecoverableError` class it was written for. Each was found by a
different per-task reviewer, each as an isolated finding.

**Got:** The final whole-branch review brief was written with the pattern named explicitly:
*"This branch had a recurring problem worth checking for residue: three separate assertions
were found to be incapable of failing. … Look for a fourth."*

It found one — and in the worst place. Gate 5's reachability predicate contained
`.any(|c| c.level > sec.level && !c.serves.is_empty())`, which never references `sec` except
for `.level`. Since the splitter emits only levels 2 and 3 and the topic had four declaring
`###` sections, the clause was unconditionally `true` for **every** `##` section, making the
assertion `true || …`. The gate whose entire job was catching unreachable sections could not
fail for the majority of them — and 1,802 B of guide content was consequently unreachable
with no waiver, while two carefully-written waivers sat decorative, short-circuited before
they were ever evaluated.

**Counterfactual:** the three prior instances were each reported as a one-off defect and
fixed as one. Nothing in the per-task review flow escalates "this is the third time" into
"look for a fourth" — each reviewer sees one diff and one instance. Without the pattern
named in the brief, a whole-branch reviewer has no reason to weight this failure mode above
its base rate, and the gate ships green and useless.

**Practice:** once a defect class has **two** instances in a work stream, name it in the
next review brief and ask explicitly for the next one. The discriminating question is never
"does this test pass" but **"what mutation of the production code would make this test
fail?"** — a question a reviewer will not ask unprompted about a test that is already green.

**Valid:** dated 2026-08-27

**Status:** validated

**Promote-when:** a second work stream reproduces it — a named-pattern review brief finding
an instance that per-task reviews missed. At that point it belongs in
`requesting-code-review`'s template rather than in an ad-hoc brief.

**Index row:** | W-28 | Naming a defect pattern in the review brief found the instance per-task reviews could not | validated |
