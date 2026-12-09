---
kind: entry
status: done
title: I shipped the defect class I had filed an hour earlier, into the doc comment of its own fix's test
closed: 2026-09-11
created: 2026-09-11
entry_kind: friction
status_since: 2026-09-11
archived: 2026-11-30
---

## F-4 — I shipped the defect class I had filed an hour earlier, into the doc comment of its own fix's test

**Valid:** invariant

**Category:** self-friction

**Severity:** med

**Status:** fixed-verified

**Observed.** Writing the fix for the params-array rule bug (`ea302e013cf7c85a`, archived), I
put a justification into a new test's doc comment that I had not checked:

> *"That matters here: the token appears in the § Development Commands region too, and a
> file-wide `contains` would pass with the carve-out deleted."*

`grep -c 'params_behind_body' CLAUDE.md` returns **1** — the sole occurrence being the
carve-out I had just written. The claim was false, and it was the *reason* given for the
test's design.

**Why this is worth an entry rather than a quiet correction.** One hour earlier I filed [[knowledge-log-bug-claim-liveness-session-log:F-3]] in
this same ledger, whose entire subject is `doctor` emitting a `detail` string that *asserts a
false cause* — prose that is confident, load-bearing, and untested by construction. I then
committed the same defect, in the same shape, into a test comment, while writing the fix for
the bug that entry supports. **Knowing the class prevented nothing.** That is `OB-1`'s measured
claim reproduced on myself: *four instances in one evening across three sessions, every one
committed by an author actively writing about that class.*

**What caught it was not care.** It was running `grep` before letting the sentence stand — the
same verify-don't-hypothesise step that had already, four times that session, inverted a
conclusion about to be published. The remedy is not "be careful with doc comments"; it is that
a causal claim in prose gets the same one-command check as a claim in code.

**The sharper half — the corrected version is a better argument than the false one.** The
scoping to the `>` blockquote is still right, for a reason reached only by being wrong: today
the scoping is *redundant*, and the redundancy is precisely what decays. The day anything else
in `CLAUDE.md` mentions that check, a file-wide assertion silently stops discriminating and
nothing reports that it has. The false version claimed present necessity; the true version
claims future necessity, which is the stronger reason to write it that way. **A fabricated
justification can defend a correct decision**, which is what makes this class survive review —
the reviewer checks the decision, agrees, and never audits the reason.

**Cost:** none shipped — caught pre-commit. `med` rather than `low` because the artifact was a
*test's rationale*, the surface a future session reads to decide whether the test still earns
its place; a false rationale there invites a correct test to be deleted as over-engineering.

**Rests on:** `grep -c 'params_behind_body' CLAUDE.md` → 1, run 2026-09-11 at HEAD `1fe07709`;
`observer-blindness:OB-1`.

**Index row:** | F-4 | 2026-09-11 | med | self-friction | fixed-verified | I shipped the defect class I had filed an hour earlier, into the doc comment of its own fix's test |
