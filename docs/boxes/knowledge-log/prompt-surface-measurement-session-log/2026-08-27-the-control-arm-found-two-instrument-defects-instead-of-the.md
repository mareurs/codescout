---
kind: entry
status: done
title: The control arm found two instrument defects instead of the effect it was added to measure — because it was the only arm whose runs differed
closed: 2026-08-27
created: 2026-08-27
entry_kind: win
status_since: 2026-08-27
archived: 2026-12-01
---

## W-24 — The control arm found two instrument defects instead of the effect it was added to measure — because it was the only arm whose runs differed

**Observed:** 2026-08-27. Asked to add the Opus hinted ceilings and an Opus
floor, I justified the floor as testing a claim about *model priors*: "is this
task answerable without tools, for a stronger model? Sonnet's 0.00 does not
transfer." It ran once and found **two instrument defects instead** ([[knowledge-log-prompt-surface-measurement-session-log:F-32]],
[[knowledge-log-prompt-surface-measurement-session-log:F-33]]), both of which had been silently corrupting the study from the start.

**Pattern:** **A control arm is the only instrument that can detect a broken
control mechanism, and it detects it by being the arm whose runs DIFFER from
each other.**

The mechanism is worth stating precisely, because it says *which* control to add
and not merely "add controls":

> Nearly every *tooled* run in this eval behaves the same way — reaches many
> dependents, fixes the bug. So a broken instrument that pairs, denies, or scores
> the wrong thing pairs values that **happen to be equal**, and produces output
> indistinguishable from correct. The defect is invisible precisely *because* the
> arms agree. An arm that produces a **different** value is the only probe that
> can separate them.

Both defects fit exactly. The FIFO queue offset ([[knowledge-log-prompt-surface-measurement-session-log:F-33]]) served every run some
earlier run's tree — invisible while every tree was the fixed one, glaring the
moment a floor run left the tree *unfixed*. The deny-list hole ([[knowledge-log-prompt-surface-measurement-session-log:F-32]]) let any
model reach a shell — invisible while Sonnet never reached for `Monitor`, glaring
the moment Opus did.

**Counterfactual, and it is concrete.** Without this arm, the two ceilings would
have run, produced clean-looking numbers, and I would have published a completed
2×2×2 with a correct headline (the hint *is* additive) resting on a "100% fix
rate" that was partly other runs' trees, and against a floor of 0.00 that
recorded Sonnet's incuriosity rather than any enforced denial. Both defects would
have survived into every future round, and the fix rate is exactly the kind of
number that gets quoted without its provenance.

**What I would have got wrong without checking.** Twice in one session the
obvious cause was the wrong one, and both were cheap to check:

1. Gate 5 failing read as "Opus answers from priors" — a *finding*. The
   transcripts showed a shell. Not a model fact at all.
2. The deny-list omission read as version drift (CLI 2.1.245 → 2.1.247 since the
   list was derived). `Monitor` is in **both** bundles. The real cause was an
   untested inference written at the same confidence as a verified fact.

**Confirming data points:**
1. [[knowledge-log-prompt-surface-measurement-session-log:F-32]] and [[knowledge-log-prompt-surface-measurement-session-log:F-33]], this session — two independent defects, one arm, one run.
2. [[knowledge-log-prompt-surface-measurement-session-log:W-23]], this session — same underlying shape one level up: re-executing found
   what re-reading structurally could not.

**Impact:** high — the arm cost ~$1 and invalidated two published metrics before
they were quoted again.

**Promote-when:** a second session where a control arm surfaces an instrument
defect rather than the effect it was added to measure. At two, promote to the
`eval-design` memory as: *"add the control whose runs will DIFFER from the
others — an instrument that is broken in a way all your arms share cannot be
detected by any of them."*

**Status:** validated — single session, two independent defects found and fixed.

**Valid:** dated 2026-08-27

**Rests on:** [[knowledge-log-prompt-surface-measurement-session-log:F-32]] and [[knowledge-log-prompt-surface-measurement-session-log:F-33]], same session — this win is their shared
counterfactual, not independent evidence.

**Index row:** | W-24 | The control arm found two instrument defects instead of the effect it measured — it was the only arm whose runs differed | validated |
