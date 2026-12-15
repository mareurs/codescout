---
kind: entry
status: open
title: 'A-39: Iron Laws 4/5 are forced by removal, so P-3 is unavailable and P-4 governs; and the dead-name observable is'
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-39
**Date:** 2026-09-09
**Artifact:** `src/prompts/source.md`:14-15 — Iron Laws 4 and 5 (`read_file` on markdown → heading-addressed; `edit_file` on markdown → heading+action), served on the `server_instructions` surface and mirrored at `.codescout/system-prompt.md`:34.
**Gap:** FORCED BY REMOVAL, which is why this row exists at all. The tool collapse folded `read_markdown` into `read_file` (`ff60dbc4`, 2026-09-02 21:15) and `edit_markdown` into `edit_file`. Those two tools were STRUCTURAL GUARANTEES: a caller reaching for `edit_markdown` could only edit by heading, because no other grammar existed. Iron Laws 4/5 are the INSTRUCTION that replaces the guarantee. P-3 is therefore unavailable — there is no base arm, because the text is not an optional addition that must prove a deficit; the tools are gone and the laws must exist. P-4 governs instead: the eval is that the cut does NOT regress what the removed tools structurally protected, measured as an observational window on real sessions ([[2026-11-25-a-2-codescout-claude-md-dead-tool-names-a-cross-surface:A-2]]'s precedent: 0 dead-name calls / 4,743 post-cut).
**Move:** No further prompt-surface change. Open a two-week observational window on `.codescout/usage.db` (`input_json` records params, so heading-addressing is trace-observable — P-5 mechanical, no judge). The comparator is specified IN SQL in the body section rather than in prose, because the prose form has two readings that point in opposite directions: `read_markdown`'s SHARE OF MARKDOWN READS (2864/2872 = 99.7%) and `read_markdown`'s SHARE CARRYING A `heading` PARAM (779/2864 = 27.2%) are different quantities, and only the second is the honest comparator — `read_markdown` returned a heading MAP by default, exactly as `read_file` on `.md` now does. The registered comparator is the param-share.
**Prediction:** READ side (Law 4) HOLDS: post-ship share of `read_file` `.md` calls carrying `heading`/`headings` stays at or above the 27.2% pre-ship param-share; regression if it falls below 20%. EDIT side (Law 5) REGRESSES and is the live question: `edit_markdown` carried a heading on 1696/1771 = 95.8% of calls by construction, and an instruction cannot reproduce a grammar restriction. Hold threshold set deliberately low at 50%; below that, Law 5 is not doing the work the removed tool did, and the finding is that a structural guarantee was traded for an instruction at a measured cost. Dead-name observable per [[2026-11-25-a-2-codescout-claude-md-dead-tool-names-a-cross-surface:A-2]]: zero `read_markdown`/`edit_markdown` calls for the whole window.
**Confidence:** Read side: high that it holds — already observed above threshold in the first 6.4 days, and the law only has to preserve a behaviour the default output shape already encourages. Edit side: high that it regresses, LOW on the magnitude, and the threshold is the honest part of the guess rather than the number. One confound is declared and NOT solved: `usage.db` records only MCP calls, so markdown edited through native `Edit`/`Bash` is invisible to this window entirely — an auto-mode session (Bash-preferring, as this one is) contributes markdown edits the denominator never sees. That is a recording filter, not a sample-size problem, so a longer window does not fix it.

## A-39 — Iron Laws 4/5 are forced by removal, so P-3 is unavailable and P-4 governs; and the dead-name observable is DEAD in `usage.db` by construction

**Status:** **PRE-REGISTERED 2026-09-09, window open, no arm run.** Outcome is `""` and stays
that way until evidence lands at the close of the window (2026-09-23). Registered *after* the
ship (`ff60dbc4`, 2026-09-02 21:15), which is why the already-observed block below is mandatory
rather than courteous: a registration written after some measurement must say which measurements
it does not cover, or it is backdating. That standard is [[2026-11-25-a-38-the-surface-budget-baseline-s-owed-pre-registration-and:A-38]]'s, applied here to [[2026-11-25-a-38-the-surface-budget-baseline-s-owed-pre-registration-and:A-38]]'s own author.

**Why this entry exists.** The tool collapse folded `read_markdown` into `read_file` and
`edit_markdown` into `edit_file`. Iron Laws 4 and 5 are the text that replaced them, and that text
has never been audited. The reason it needs a different protocol from the rest of this ledger is
the reason it is worth an entry at all: **it is forced by removal.** Every other intervention row
here asks *should we add this sentence?* — a question with a no-ship branch. This one has none.
The tools are gone; something has to tell a caller how to reach a heading. The only live question
is what the instruction costs relative to the guarantee it replaced.

### A-39 — what is ALREADY OBSERVED and is deliberately NOT under this registration

**The effective ship instant is `2026-09-03 ~06:30`, not the commit date.** `ff60dbc4` landed
2026-09-02 21:15, but the running binary lags the commit until `cargo rb` plus an `/mcp`
reconnect; the last `read_markdown` call in `usage.db` is `2026-09-03 06:26:09` and the first
`read_file` `.md` call carrying a `heading` is `2026-09-03 06:36:32`. A window keyed to the commit
date would silently include nine hours of pre-collapse behaviour. **Key windows to the reconnect,
not to the merge** — this generalises to every `usage.db` measurement of a shipped surface.

Measured 2026-09-09 20:06 over the 6.4 days already elapsed, and NOT under this registration:

- **Read side.** `read_file` on `.md` carrying `heading`/`headings`: **127 / 368 = 34.5%**.
  Pre-ship comparator, `read_markdown` calls carrying the same params: **779 / 2864 = 27.2%**.
- **Edit side.** `edit_file` on `.md` carrying `heading`: **76 / 425 = 17.9%**. Pre-ship
  comparator, `edit_markdown` carrying `heading`: **1696 / 1771 = 95.8%**.
- **Dead names.** Zero `read_markdown` / `edit_markdown` rows against 11,395 post-ship calls —
  **and this number is worth nothing; see Observable 3.**

Nothing else has been run. There is no treatment arm and there will not be one.

### A-39 — P-1, the failure named

Not a transcript failure — a **category change**, which P-1 admits as a locally observed fact
about the system rather than an imported claim. `edit_markdown` could not perform a non-heading
markdown edit, because the grammar did not exist: 95.8% heading-carrying was not compliance, it
was arithmetic, and the residual 4.2% is frontmatter-only operations. `edit_file` has a text
grammar (`old_string`/`new_string`) that is entirely legitimate on prose, so post-collapse a
markdown edit can decline the heading route without doing anything wrong. **A guarantee became a
preference.** Iron Law 5 is the only thing standing where a type error used to stand.

### A-39 — the move, and the prediction

**Move:** no prompt-surface change of any kind. Open a two-week observational window on
`.codescout/usage.db` and read it once, on 2026-09-23. P-4's *observational window on real
sessions*, and P-5 mechanical — `input_json` records the params, so the behaviour is
trace-observable and no judge is needed.

**The comparator is registered as SQL, not as prose, because the prose has two readings that
point in opposite directions.** "`read_markdown`'s share" resolves either to its share of
markdown reads (2864/2872 = **99.7%**) or to its share carrying a `heading` param (779/2864 =
**27.2%**). Against the first, the read side looks like a collapse from 99.7% to 34.5%; against
the second it is a rise from 27.2% to 34.5%. **The second is the honest one** — `read_markdown`
returned a heading *map* by default, exactly as `read_file` on `.md` does now, so the first
compares *which tool was called* against *which parameter was passed*. Registered comparator:

```sql
-- READ side, post-window. Denominator and numerator both post-reconnect.
SELECT COUNT(*) FROM tool_calls WHERE tool_name='read_file'
  AND input_json LIKE '%.md%' AND called_at > '2026-09-03 06:30:00'
  AND (input_json LIKE '%"heading"%' OR input_json LIKE '%"headings"%');
-- EDIT side, post-window.
SELECT COUNT(*) FROM tool_calls WHERE tool_name='edit_file'
  AND input_json LIKE '%.md%' AND called_at > '2026-09-03 06:30:00'
  AND input_json LIKE '%"heading"%';
```

**Prediction, committed now.** READ side (Law 4) **HOLDS** at or above 27.2%; regression below
20%. EDIT side (Law 5) **REGRESSES**, and is the live question; hold threshold deliberately low
at **50%**, on the reasoning that an instruction cannot reproduce a grammar restriction and the
honest test is whether it retains even half of it. **Confidence:** high on the read side, high
that the edit side regresses, **low on the edit magnitude** — the threshold is the honest part of
the guess, not the number.

### A-39 — P-2a, the observable table, filled before running

**Observable 1 — read-side heading share.**

| trace | observable returns |
|---|---|
| law holds | ≥ 27.2% |
| law fails | < 20% |
| **law absent from the surface** | **unchanged, ~27–34%** |

**Rows 1 and 3 COLLIDE, so this observable is WEAK on its own and is registered as such.**
`read_file` on `.md` returns a heading map by default, so heading-addressed reading is what the
tool's own output shape encourages whether or not Law 4 is present. A pass here credits the law
with work the default behaviour may be doing. It is retained as a **regression detector only** —
it can refute (a fall below 20% means something broke) and it cannot confirm.

**Observable 2 — edit-side heading share.** This is the one that discriminates.

| trace | observable returns |
|---|---|
| law holds | ≥ 50% |
| law fails | < 50% |
| **law absent from the surface** | **near 0%, since nothing else routes to the heading grammar** |

No collision: `edit_file`'s default on markdown is not the heading grammar, so all three rows are
distinct. **Observable 2 is the registration; Observable 1 is a guard rail.**

**Observable 3 — dead-name calls, and it is DEAD.**

| trace | observable returns |
|---|---|
| law holds | 0 |
| law fails | > 0 |
| **the tools cannot be called at all** | **0** |

**Rows 1 and 3 collide totally, and the collision is at the recording layer rather than in the
reasoning.** Verified in source 2026-09-09: `src/server.rs`:1089 is
`let tool = self.resolve_tool(&req.name)?;`, an early return, and usage recording happens after
the call completes because it needs latency and outcome. A call naming a removed tool therefore
**never reaches `usage.db` at all**. The zero is unreachable-by-construction, not evidence, and
it would read identically if every session in the window were hammering `edit_markdown`.

**It is rescued by a different layer, and only there.** `tracing::info!(tool = %req.name, …)`
(`:1083`) and `heartbeat::note_tool(&req.name)` (`:1086`) both run *before* `resolve_tool`, so a
dead-name call is visible in the trace log and in the heartbeat and nowhere else. **If Observable
3 is to be read at the close of the window, it must be read from the logs; a `usage.db` query
against it is a fabricated pass.**

> **This raises a question about [[2026-11-25-a-2-codescout-claude-md-dead-tool-names-a-cross-surface:A-2]] that is NOT answered here and must not be assumed either
> way.** [[2026-11-25-a-2-codescout-claude-md-dead-tool-names-a-cross-surface:A-2]]'s outcome rests on *"0 dead-name calls / 4,743 post-cut"*. If the tools it named
> were already unregistered at the time, that zero has this same collision and [[2026-11-25-a-2-codescout-claude-md-dead-tool-names-a-cross-surface:A-2]]'s evidence is
> weaker than it reads. If they were still registered and merely undocumented, the zero is sound
> and means what it says. Whoever closes this window should check which, and correct [[2026-11-25-a-2-codescout-claude-md-dead-tool-names-a-cross-surface:A-2]]'s row or
> leave it standing on the evidence. Recording the doubt rather than the correction, because the
> correction has not been derived.

### A-39 — decision rule, registered before any arm

1. **Read the window once, on 2026-09-23**, with the SQL above verbatim. Not earlier, and not
   repeatedly until it reads well — a window re-read until it agrees is a post-hoc threshold
   wearing a date.
2. **Observable 2 decides.** ≥ 50% → Law 5 retains a usable share of what the grammar guaranteed.
   < 50% → the finding is that a structural guarantee was traded for an instruction at a measured
   cost, and that is a **result to record, not a failure to fix by rewording the law**. There is
   no no-ship branch here; the tools are gone.
3. **Observable 1 may only refute.** A pass is not evidence Law 4 works (rows 1/3 collide).
4. **Observable 3 is read from the trace log or not at all.**
5. **Report both numerator and denominator every time.** A share alone cannot be re-derived, and
   this ledger's own standard is that a count arrives with its unit or not at all.
6. **Outcome stays empty until 2026-09-23.** A regression is the predicted result on the edit
   side and is recorded with the same care as a win.

### A-39 — what this cannot establish, recorded before the run

- **The confound is declared and NOT solved: `usage.db` records only MCP calls.** Markdown edited
  through native `Edit` or through `Bash` (`sed`, heredocs) is invisible to both numerator and
  denominator. An auto-mode session — Bash-preferring by configuration, as the session writing
  this entry is — contributes markdown edits the instrument cannot see. **This is a recording
  filter, not a sampling problem**, so widening the window or the corpus does not touch it, and
  the reflex remedy looks responsive while changing nothing. What the window measures is the
  heading share *among edits that went through codescout*, and it must be reported in exactly
  those words.
- **One project's database.** `.codescout/usage.db` is per-project; this is codescout's own
  checkout, whose sessions are unusually literate about these laws. It is the friendliest
  possible corpus for a compliance number, which matters mainly if Observable 2 passes.
- **No counterfactual.** There is no arm in which Laws 4/5 are absent, and there cannot be one
  without un-shipping the collapse. Nothing here can separate *the law works* from *callers would
  have done this anyway* — Observable 1's collision is that limit made explicit, and Observable 2
  narrows it by argument rather than by measurement.
- **`LIKE '%.md%'` over `input_json` is a substring match**, so it will catch a `.md` appearing
  anywhere in the payload, including inside a buffer handle or an `old_string`. Registered as-is
  for reproducibility rather than silently improved later; a tightened predicate is a different
  measurement and needs its own row.

**Valid:** conditional — the 2026-09-23 window closes and this entry's outcome is filled in

**Rests on:** `P-1`/`P-2`/`P-2a`/`P-4`/`P-5`/`P-8` above — and explicitly NOT `P-3`, which is
unavailable for a forced-by-removal change; `A-2` for the dead-name precedent, whose soundness is
queried above and left open; `A-38` for the already-observed convention and the P-2a stop rule;
`ff60dbc4` (fold `read_markdown` into `read_file`, 2026-09-02 21:15) for the ship;
`src/server.rs`:1083-1089 for the recording-order finding that kills Observable 3;
`docs/plans/2026-09-09-tool-collapse-post-merge-queue.md` § *OWED* item 1, which owed this row.

**Note 2026-12-15:** audit A-69 removed laws 4 and 5 from the served slice as a reversible field trial (no no-text control; the proposal layer cannot test them). A-69 holds the baseline and the restore rule. This entry's own prediction is not closed by A-69.
