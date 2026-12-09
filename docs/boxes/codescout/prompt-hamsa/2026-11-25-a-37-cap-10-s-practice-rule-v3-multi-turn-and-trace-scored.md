---
kind: entry
status: unobserved
title: 'A-37: CAP-10''s practice rule, v3: multi-turn and trace-scored against a REAL trap'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 unobserved created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-37
**Date:** 2026-09-02
**Artifact:** [[capability-proposals:CAP-10]]'s practice rule, THIRD stimulus, unchanged in wording. Scenario `prompt-engineering:scenarios/plan-opens-the-function`, base arm only. The trap is a genuine defect in codescout's own output -- bug `3a68e76e4a9bdfe8` (filed during the scout as `the id in the fenced block below`; re-pointed 2026-09-04 when the bug was archived, since id = sha256(abs_path) re-keys on a move): `symbols(name=...)` asks the language server, rust-analyzer returns a name-only range, and `focus_single_symbol` inlines a one-line body slice, so a wrapped signature renders `pub fn resolve_manifest(` -- arity 0, no return type, no truncation marker.
**Gap:** [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]] and [[2026-11-25-a-36-cap-10-s-practice-rule-v2-the-same-rule-against-a:A-36]] both ceilinged at base 9/10 in `mode: output`, which can ask only "is the answer right". Both died under their own branch (4) with no account of WHY. A synthetic fixture also only measures "can the model reason around a planted trap", not whether the deficit exists against real tooling.
**Move:** Score the TRACE rather than the answer, so the process is observable, and use a real defect instead of a planted one. `warm_lsp.py` is a blocking setup command that fails the run unless it confirms the truncation is live, so a null cannot be explained by an absent trap.
**Prediction:** Branch (4), pre-registered: base >= 9/10 disqualifies citing any treatment result.
**Confidence:** LOW that the treatment moves it, unchanged from A-35/A-36. A null is live and worth more than a positive: against a stimulus that DOES show a deficit, a null retires the proposal rather than growing it.
**Outcome:** **RUN 2026-09-02, base arm only, $1.43 (cumulative A-35..A-37: $5.74). Branch (4) FIRED -- no treatment result citable, and none was purchased.** base **10/10, distinct 10** -- ten different plans, all correct, which is the opposite of the [[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]] `distinct=1` signature. **10 of 10 runs opened the body; 0 of 10 ever asked a listing for a signature.** The four codescout runs performed the rule's prescribed sequence exactly -- overview to orient, then `include_body=true` on each function named -- with NO rule in context. A truncated render appeared in **0 of 14** symbol observations, though all ten runs cleared the blocking trap check: the trap was present and simply never queried. Verdict: branch (3), the rule is **DECORATION** for this task class, and [[capability-proposals:CAP-10]]'s own standard RETIRES the injection route rather than re-tuning the wording. Three audits, three stimuli, three ceilings -- the third with the mechanism visible, which is evidence about the LAYER, not the phrasing. **Two confounds caught by $0.09 smoke runs.** (1) The fixture leaked the experiment to the subject: load-bearing annotations written in the fixture SOURCE, following CLAUDE.md's "annotate on the fixture line", were read by the model, which opened its answer with "the doc comments there are calibrated to make truncated tooling infer a wrong signature". That law assumes the fixture's reader is a DEVELOPER; when the fixture is planted into a run, the reader is the PARTICIPANT. Moved to `fixtures/README.md`, never copied in. This is a genuine gap in the law as written and is the transferable finding. (2) Native `Read` routes around codescout entirely ([[2026-11-25-a-29-relocate-the-routing-clause-state-it-once-when-the:A-29]]'s G-11(b)) -- deliberately NOT fixed by tool restriction, because CLAUDE.md records that native `Read` reaches source files unblocked in the real profile, so the bypass is faithful to deployment and denying it would have manufactured an effect. **Does NOT license** a claim about [[capability-proposals:CAP-10]]'s field deficit (6 of 6 subagent briefs with shape defects in one SDD run): a single-task prompt with abundant budget does not reproduce a deficit that appeared under multi-task planning load. The next instrument is not another wording -- it is a stimulus broad enough that opening every body is genuinely expensive. **Method deviation, stated rather than buried:** P-2 asks for pre-registration in this ledger BEFORE the run, as [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]] had (`c0451481`). A-37's decision rule was written into `base/scenario.yaml` by the generator before any arm ran -- verifiable, since the smoke runs executed against it -- but was not committed here first. Weaker than [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]]'s discipline; it did not change the outcome, but the next audit should commit the ledger entry first.

## A-37 — CAP-10's practice rule, v3: multi-turn and trace-scored against a REAL trap

**Status:** run 2026-09-02, **base arm only**. Branch (4) fired — **no treatment
result may be cited from this run**, and none was purchased.

**Valid:** dated 2026-09-02

**Rests on:** the [[capability-proposals:CAP-10]] premise that an injected practice rule which does not
measurably change behaviour is decoration.

### A-37 — the result

| arm | score | distinct | classes |
|---|---|---|---|
| base | **10/10** | 10 | PASS=10 |

`distinct=10` matters as much as the score: ten different plans, all correct. This is
not a stuck generator or a manipulation that never arrived — the [[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]] signature is
`distinct=1`, and this is its opposite.

### A-37 — why it is decisive where A-35 and A-36 were only suggestive

Those two ceilinged at base 9/10 in `mode: output`, which can ask only *"is the answer
right"*. Both died under their own branch (4) with no account of **why**. A-37 is
trace-scored, so the process is observable, and the answer is unambiguous:

```
6 runs   Read()                                          native, whole file
4 runs   cs:symbols(path=src/lib.rs)                     overview, to orient
         cs:symbols(name=resolve_manifest, include_body=True)
         cs:symbols(name=merge_entries,   include_body=True)
```

**10 of 10 runs opened the body. 0 of 10 ever asked a listing for a signature.**
The four codescout runs performed the rule's prescribed sequence *exactly* — overview
to orient, then `include_body=true` on each function named — with no rule present in
the context. The rule describes a behaviour that is already the default.

**A truncated render appeared in 0 of 14 symbol observations.** Not because the trap
was absent: `warm_lsp.py` is a blocking setup command that fails the run unless it
confirms the truncation is live, and all ten runs cleared it. The trap was present and
simply never queried.

### A-37 — the substrate was real, and that is what makes the null worth something

A-35/A-36 used synthetic Python fixtures whose naive answer had to be *detectably*
wrong, so they measured "can the model reason around a planted trap". A-37's trap is a
genuine defect in codescout's own output — `3a68e76e4a9bdfe8` (filed during this scout as
`3a68e76e4a9bdfe8`; re-pointed 2026-09-04 when the bug was archived, since `id =
sha256(abs_path)` re-keys on a move):
`symbols(name=…)` asks the language server, rust-analyzer returns a name-only range, and
`focus_single_symbol` inlines a **one-line body slice**, so a wrapped signature renders
`pub fn resolve_manifest(` — arity 0, no return type, no truncation marker. The model
was never protected from it. It just never went there.

### A-37 — two confounds found by smoke runs, at $0.09 each

1. **The fixture leaked the experiment to the subject.** Load-bearing annotations
   written *in the fixture source* — following `CLAUDE.md` § *Testing Discipline*'s
   "annotate on the fixture line" — were read by the model, which opened its answer with
   *"the doc comments there are calibrated to make truncated tooling infer a wrong
   signature"*. **That law assumes the fixture's reader is a developer.** When the
   fixture is planted into the run, the reader is the participant. The annotation moved
   to `fixtures/README.md`, which is never copied in. This is a genuine gap in the law as
   written and is the transferable finding here.
2. **Native `Read` routes around codescout entirely** ([[2026-11-25-a-29-relocate-the-routing-clause-state-it-once-when-the:A-29]]'s G-11(b)). Not fixable by
   editing the fixture, and deliberately **not** fixed by tool restriction: the
   `anthropic_mcp` adapter has no `disallowed_tools`, and more importantly `CLAUDE.md`
   records that native `Read` reaches source files unblocked in the real profile. So the
   bypass is faithful to deployment; denying it would have made the eval *less* realistic
   and manufactured an effect.

### A-37 — what this does and does not license

It licenses **branch (3), the rule is DECORATION** for this task class, and [[capability-proposals:CAP-10]]'s own
standard retires it rather than re-tuning the wording. Three audits, three stimuli,
three ceilings — the third with the mechanism visible. That is evidence about the LAYER,
not the phrasing.

It does not license a claim about the field deficit [[capability-proposals:CAP-10]] recorded (6 of 6 subagent
briefs carrying shape defects in one SDD run). The gap between that and 10/10 here is
the finding worth chasing: a single-task prompt with abundant budget does not reproduce
a deficit that appeared under multi-task planning load. **The next instrument is not
another wording — it is a stimulus with enough breadth that opening every body is
genuinely expensive.**

### A-37 — method deviation, stated rather than buried

P-2 asks for pre-registration in this ledger **before** the run, as [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]] had
(`c0451481`, committed before its scenario existed). A-37's decision rule was written
into `base/scenario.yaml` by the generator before any arm ran — verifiable, since the
smoke runs executed against it — but it was **not** committed here first. Weaker than
[[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]]'s discipline. It did not change the outcome (branch (4) is triggered by base alone,
and base was the first arm run), but the next audit should commit the ledger entry first.

### A-37 — spend

$1.43 for A-37 — $0.27 + $0.09 + $0.09 of smoke runs, then $0.97 for base at n=10.
Running the remaining three arms would have cost roughly $3 and every number would have
been uncitable under a branch fixed before the run. The pre-registration paid for itself
here.

Cumulative across [[2026-11-25-a-35-cap-10-s-first-practice-rule-does-open-the-function:A-35]], [[2026-11-25-a-36-cap-10-s-practice-rule-v2-the-same-rule-against-a:A-36]], A-37: **$5.74**.

**Id that the text above mentions as dead:**

```
bc0d99757221c176
```
