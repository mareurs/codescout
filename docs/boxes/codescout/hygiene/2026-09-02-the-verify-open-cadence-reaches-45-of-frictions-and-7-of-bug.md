---
kind: entry
status: done
title: The verify-open cadence reaches 45% of frictions and 7% of bug files, and reports the shortfall as a clean backlog
closed: 2026-12-25
created: 2026-09-02
entry_kind: meta
log:
- '2026-12-25 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

## HY-25 — The verify-open cadence reaches 45% of frictions and 7% of bug files, and reports the shortfall as a clean backlog

**Valid:** dated 2026-09-02

**Verdict:** miss — the cadence ran, returned a small reassuring number, and the number was
an artifact of two predicates I chose rather than a property of the corpus.

**Observed:** 2026-09-02, running CLAUDE.md § *Session Intelligence Trackers*' verify-open
cadence — *"before any 'what's open?' report or backlog triage, reconcile session-log
entries with `Status: open` older than 14 days"* — after I had already told the user
"30 open bugs" without running it.

**What the sweep actually found is nothing: zero un-reconciled items.** Two entries needed
flipping (`bug-fix-session-log:F-65`, `resume-embedding-transport-stages-1-3:ET-5`), both
fixed weeks ago; all 30 open bug files reconcile. The corpus is healthy. **The instrument
is not**, and that is this entry.

### Defect 1 — `Status: open` is one token with two meanings, and the cadence cannot tell them apart

155 live entries under `docs/trackers/` carry `**Status:** open`. **75 of them are `R-N`**,
where `open` means *"not yet promoted into the served skill"* — a promotion state, not an
unresolved friction. `R-4`'s own line reads `**Status:** open — verdict `miss` (Index row).
Not promoted; not back-cited in the served `SKILL.md`.` Nothing about it is a task to
reconcile against code, and no reconciliation could ever close it.

Run the cadence's query literally and **48% of the population is a different question wearing
the same word.** This is CLAUDE.md § *Parsers Over a Namespace*, the **no-disambiguator**
half, applied to the tracker vocabulary rather than to a parser: one namespace, two
semantics, no escape and no qualifier. The friction-style population is 69, not 155.

### Defect 2 — the cadence is keyed on age, and most of its population has no date

Of those 69 friction entries, **45 carry `**Valid:** dated`; 24 do not** — 5 in
`observer-blindness.md`, 4 each in `bug-fix-session-log.md` and
`prompt-surface-measurement-session-log.md`, the rest scattered. An undated entry is not
"recently checked", it is **unreachable by a rule that filters on age** — and it exits the
filter looking identical to a fresh one.

Worse on the bug-file side: `last_verified:` is the field that answers *"how long since
anyone checked?"*, and it is present on **2 of 30** open bug files. My first pass keyed on
`opened:` instead, flagged 3 files as stale, and **2 of the 3 had been re-verified on
2026-08-26** — 7 days earlier — with the stamp sitting in frontmatter I had not read. The
predicate answered *"how old is this bug?"*, which is not the question.

**Both defects fail in the same direction and it is the dangerous one.** Neither returns an
error; both return a **small number**, which reads as *"the backlog is clean"* — the exact
reassurance that stops the next person looking. `R-104`'s law, arriving as a full answer
rather than as a zero.

**Cost:** none realised — the corpus happened to be clean. The cost is counterfactual and
recurring: any future run reports on ≤65% of frictions and ≤7% of bug files while sounding
complete.

### This is the second datapoint on `HY-2`'s proposal, and `HY-2` demonstrates the defect on itself

`HY-2` (2026-08-06) closed with exactly the remedy this sweep needed and did not have:

> *"when a detector reports zero findings, the sweep entry should record **when that surface
> was last reconciled**, so a future reader can distinguish 'clean because maintained' from
> 'clean because the detector missed'. Without that, a run of zero-finding sweeps is
> indistinguishable from a broken detector."*

It has stood `open`/unimplemented for 27 days, and today's run is the recurrence it
predicted: I got a near-zero and had to reconstruct by hand — per file, from frontmatter
and commit archaeology — which of the two it was. **That reconstruction is the whole cost,
and it recurs every sweep.**

**And `HY-2` is itself invisible to the cadence.** It carries `**Status:** open`, it is
27 days old, and it has **no `**Valid:**` field** — so it is one of the 24 undated friction
entries defect 2 counts, and my scan could not surface it. I found it by reading heading
lines, not by querying. The entry proposing the fix for this blind spot sits inside the
blind spot. That is not irony worth a sentence; it is the argument for option 3 over
options 1 and 2, because a convention nobody can query is exactly what a gate is for.

**Also confirmed against `HY-2`:** its reading of
`2026-07-18-symbols-overview-include-body-ignored-and-search-flake.md` as *correctly* open
(Bug B unconfirmed) still holds — the file now carries `last_verified: 2026-08-26`, so it
has been re-checked since, and my first pass mis-flagged it only because I keyed on
`opened:`.

### CORRECTION, same day, before anything was built: option 3 already ships, and defect 2 is narrower than stated above

Everything above this heading is left as written. It was wrong in a way worth keeping, because the error is `R-104`'s prohibition form — *a proposed fix asserts that X is not already done* — and I published it as a **worklist item**, which is the shape that gets acted on.

**`scan_cited_but_undeclared` exists at `src/librarian/tools/doctor.rs:3018` and is wired into `call` at `:369`,** alongside `scan_conditional_past_due` (`:354`), `scan_dated_stale` (`:363`) and `scan_validity_unparseable` (`:375`). It is the plan's Task 7
(`docs/superpowers/plans/2026-08-20-statement-validity-layers-1-2.md:1075`), shipped. `src/librarian/statements.rs` carries the fence-aware, first-wins, nested-truncating `**Valid:**` parser behind it. **I proposed rebuilding a subsystem that had been running for two weeks.**

**What led me there was a stale doc comment, not an absence.** `scan_dated_stale`'s own docs read *"an entry with no declaration is a different, **not-yet-shipped** check's business (Task 7…)"* — true when written, false since, and it is the sentence I reasoned forward from. Corrected in the same commit as this entry. Doc-vs-code drift inside the very subsystem that exists to detect claim decay.

**And the mechanism is not idle — it fires.** `librarian(action="doctor")`, 2026-09-02, this project:

| check | count |
|---|---|
| `entry_dated_stale` | 8 |
| `entry_conditional_past_due` | 3 |
| `entry_cited_from_outside_but_undeclared` | 2 |
| `validity_unparseable` | 0 |

Plus **102 more entry-validity rows scoped out** to 7 other project roots — 115 corpus-wide. Highest-exposure row is `R-49` (dated 2026-07-28, 35 days, **exposure 17**), a law promoted into the served reconnaissance skill.

**Defect 2, corrected.** I framed "only 45 of 69 friction entries carry a date" as coverage lost. `doctor` gates on `EXPOSURE_THRESHOLD = 5` — citations *from other files* — on the stated principle that **a decayed fact nothing cites costs nothing.** That is a better instrument than mine: it prices by consequence where I priced by age, and an undated entry nothing cites is correctly not a finding. The residue defect 2 actually names is undated entries **above** the exposure gate, which is what `entry_cited_from_outside_but_undeclared` reports, and today that is **2** — not 24. Defect 1 is untouched by this: `doctor` never reads `**Status:**`, so the `R-N` overload is purely a hazard for the *human* cadence in CLAUDE.md.

**So the real gap is neither of the two I named.** It is that **`doctor` is manual and nobody runs it.** Thirteen findings sat unread here while I hand-rolled two Python scripts to rediscover a worse version of the same question. That is CLAUDE.md § *Testing Discipline*: **loudness is a property of a PATH, not of a failure** — an alarm nothing reaches is exactly as informative as no alarm. The instrument is correct, priced, deterministic, tested to ~20 cases, and unobserved.

**Mechanism status:** one built and unwatched; one unbuilt.

1. **Reach the check's output** — the real gap. `doctor` runs only when someone types it. Candidate shapes: the `tracker-hygiene` skill's sweep calling it (cheapest — the sweep already exists and already has a reader), or the SessionStart banner surfacing a non-zero entry-validity count. **Not** a pre-commit gate: these are worklists, not verdicts, and every one of them needs a human to re-run a measurement and judge.
2. **Disambiguate `Status: open`** — defect 1, still unbuilt and still valid. One CLAUDE.md sentence scoping the cadence to friction-style ledgers and excluding `R-N`, whose `open` is a promotion state.
3. ~~Gate on undeclared validity~~ — **shipped as Task 7.** Struck rather than deleted, so the next reader finds out it was proposed and already existed.

**Superseded from the section above:** the three-option list ending *"option 1 is a one-sentence CLAUDE.md change and is the one to take first"* — option 3 of that list was already built, and the option that matters most (reaching the output) was not on it at all.

### The original three options, as written before the correction — kept because option 3 is the error

**Mechanism status:** none yet. Three candidate shapes, cheapest first, none taken
unilaterally because each touches a convention rather than a defect:

1. **Give the cadence a population.** State in CLAUDE.md that it covers friction-style
   ledgers (`F-N`/`W-N`/`ET-N`/`T-N`/…) and **not** `R-N`, whose `open` is a promotion
   state. One sentence; closes defect 1 for a reader, not for a query.
2. **Rename the R-N field.** `**Promotion:** open|promoted` disambiguates at the source and
   makes the cadence's naive query correct by construction. Touches 120 entries — the kind
   of population CLAUDE.md § *Observer Blindness* says to grep `tests/` and
   `scripts/pre-commit-*` for before starting.
3. **Make undated entries visible.** A gate asserting every `**Status:** open` friction
   entry carries a `**Valid:**`, and every open bug file a `last_verified:`. Turns silence
   into a failure. This is the only one that catches when nobody is worried.

**Rests on:** `scratchpad/verify_open3.py` (prefix-split over `docs/trackers/**`, archived
excluded) and `scratchpad/verify_bugs.py` (frontmatter field-presence over
`docs/issues/*.md`), both 2026-09-02. Positive control on the `**Valid:**` grammar found
**four** shapes where the skill documents two — `dated` 58, `NO_VALID_FIELD` 71,
`invariant` 27, `conditional` 11, plus one malformed — so `invariant`, the third-largest,
was a shape I did not predict and would have mis-binned as undated.

**Status:** open — findings recorded, no mechanism built; option 1 is a one-sentence
CLAUDE.md change and is the one to take first.

## Closed

D16 reads every running collection by its own stale_after

Evidence: ../claude-plugins/codescout-companion/skills/tracker-hygiene/SKILL.md:97
