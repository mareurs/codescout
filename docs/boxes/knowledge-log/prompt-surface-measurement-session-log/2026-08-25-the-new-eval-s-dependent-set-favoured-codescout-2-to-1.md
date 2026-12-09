---
kind: entry
status: done
title: The new eval's dependent set favoured codescout 2-to-1 before a single run
closed: 2026-08-25
created: 2026-08-25
entry_kind: friction
status_since: 2026-08-25
archived: 2026-12-01
---

## F-15 — The new eval's dependent set favoured codescout 2-to-1 before a single run

**Valid:** dated 2026-08-25

**Observed:** 2026-08-25, first draft of the blast-radius spec, §4.

**When:** After the design was agreed and before the plan was written.

**Expected:** six reference forms chosen so that no single lexical pattern enumerates
the dependent set — a difficulty property.

**Got:** the six forms were *also* an asymmetry. Two of them (aliased call site,
package re-export) are found by LSP `references` and missed by a lexical grep. Exactly
**one** (a `getattr`-resolved dict string) was missed by LSP and found by grep. So the
instrument offered codescout **two** available points against native's **one**, by
construction, before any measurement was taken.

**Probable cause:** I enumerated the forms by asking *"what would a grep miss?"* — a
question that silently frames codescout as the subject and native as the baseline.
The mirror question, *"what would `references` miss?"*, was asked once and answered
once. One row is not a category; it is an afterthought.

**How it was caught:** the user asked *"maybe we can add even more, 6?"* — a question
about **count**. Re-deriving the count forced a re-derivation of the **composition**,
which is where the asymmetry was. Nothing in my own review had looked at the balance,
and the spec had already been written and committed.

**Severity:** high — the eval would have produced a codescout-favouring result that
looked measured. It would have passed every gate in the spec, because no gate checks
the instrument's own bias, and there is no downstream check that would have caught it:
the leak sweep looks for oracles, not for asymmetry.

**Fix:** rebalanced to **2 / 2 / 2** — two forms both toolchains find, two only LSP
finds, two only a lexical sweep finds. The second LSP-invisible form uses a different
mechanism (config-file dispatch, not a second `getattr`), so one implementation slip
does not decide the codescout-loses case. The module-attribute form was dropped to make
room, since rows 1–2 already cover "both find it".

**Status:** fixed-verified — spec §4 rewritten before the plan was written; the
reasoning is recorded in the spec's own review-checklist section so a reversal is
informed.

**Generalisation (promoted to memory `eval-design`):** an eval in which the tool under
test can only win is an advertisement, not a measurement. Enumerate the ways the
subject **loses** with the same effort spent on the ways it wins, and count them. If
the counts differ, the instrument is biased before the first run and no amount of
sample size fixes it.

**Index row:** | F-15 | The new eval's dependent set favoured codescout 2-to-1 before a single run | fixed-verified |
