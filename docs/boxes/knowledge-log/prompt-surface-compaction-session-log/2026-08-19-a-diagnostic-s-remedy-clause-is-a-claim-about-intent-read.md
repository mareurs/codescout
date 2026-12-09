---
kind: entry
status: done
title: A diagnostic's remedy clause is a claim about intent — read the artifact's own policy before obeying it
closed: 2026-08-19
created: 2026-08-19
entry_kind: win
status_since: 2026-08-19
archived: 2026-12-01
---

## W-11 — A diagnostic's remedy clause is a claim about intent — read the artifact's own policy before obeying it

**Observed:** 2026-08-19. Task was to close `doctor`'s last structural finding in this
repo — give `docs/trackers/provenance-subsystem.md` its 42 missing `## PV-N — <title>`
entry headings. Scouting the file first turned the task into a defect in the diagnostic.

**Pattern:** Separate a finding's **count** from its **remedy clause**. The count is
usually measured. The remedy clause is usually an inference about what the author *meant*,
and a checker that reads only its own two inputs cannot observe intent. Before acting on
it, read the artifact's own stated policy — a ledger, config or schema often documents the
convention that makes the "defect" correct behaviour.

Here the two clauses failed differently:

| Clause | Status |
|---|---|
| "42 of 68 entries have no heading" | measured, correct |
| "every citation of them resolves to nothing" | **vacuously true** — there are no citations |
| "This ledger defines its other entries, so these are omissions — add a heading for each" | **false for this ledger** |

The file states the opposite policy three lines above its first entry heading: the
defining-sections block carries a heading for every `PV-N` *another file references*, added
when the entry is first cited from elsewhere. Define-on-citation is coherent, and the
ledger follows it exactly.

**Measured before believing either side** — the question is not "how many lack headings"
but "is any *cited* entry undefined", since a dangling citation is the only harm the rule
exists to prevent:

- defined by a heading: **26** ids
- cited by any other file: **25** ids — a strict subset
- **cited but undefined: 0**
- `link_scan` over 1075 artifacts and 3883 citations: 538 dangling, 423 ambiguous, and
  **not one carries a `PV-` token**; `cross_repo` likewise.

**Sampling trap avoided on the way:** `grep -c 'PV-'` against the `link_scan` result
buffer returned 0 — but that buffer caps `dangling` and `ambiguous` at 50 rows each
against populations of 538 and 423. A zero from a truncated sample is evidence about the
sample. The conclusion rests on the direct id comparison instead.

**Correction, 2026-08-19 (later the same day).** The measurement above is accurate as
scoped — *cited by any other file* — but the gloss drawn from it, that the 42 undefined
entries are entries nothing references, is **too strong**. It never checked the ledger's
own body. Measured directly:

| token | occurrences in the ledger | defining heading |
|---|---:|---:|
| `PV-12` | 8 | 0 |
| `PV-3` | 3 | 0 |
| `PV-20` | 2 | 0 |
| `PV-1`, `PV-9` | 1 each | 0 |

So at least five undefined entries are cited in the ledger's own prose — `PV-12` eight
times, including inside a section heading. A reader following any of them lands nowhere.
Those are **real** navigational breaks, not policy.

**Second correction, same day: "at least five" was 33.** The table above is a sample of
eight tokens; five of them had occurrences, and that five was written down as though it
were the population. It is not — it is the sample's count, which is **[[knowledge-log-prompt-surface-compaction-session-log:W-4]]'s exact failure,
on the third pass over this one question**, in an entry whose own text already warns about
a truncated sample twice. Measured by the shipped check across the whole corpus:

> 42 of 68 `items` entries have no heading. **Cited despite that: 33** … **Uncited: 9**

The running tally on this single question: *42 omissions* → *0 cited* → *~5 cited* →
**33 cited, 9 uncited**. Every hand-measurement was wrong, in a different direction each
time, and each felt like a correction of the last. The one that held was the one that read
the whole population instead of sampling it — which is the tool, not the reasoning.

What survives unchanged: the ledger's define-on-citation convention is real and documented,
no *external* citation dangles, and the diagnostic still asserted a cause it could not
observe. What does not survive: "add 42 headings" was wrong, but so is "add none" — the
correct answer is the partition the filed bug proposes, and this measurement is now the
strongest argument for building it. The truncated `link_scan` buffer could not have settled
this either way, which is the sampling trap noted below biting a second time on the same
question.

**Counterfactual:** obeying the finding adds 42 headings to an 1100-line tracker for
entries nothing references, contradicts the file's documented convention at 42 places, and
then *silences the diagnostic* — so the false premise becomes invisible and permanent.
Nothing downstream would ever have flagged it.

**Second-order, and the more valuable half:** the same unsupported leap lived on the
**write path** — `undefined_in_body_note` told an author *"so this one is an omission"* on
every `append_entry` to any such ledger. Found only by sweeping for the phrase rather than
repairing the surface that happened to report the problem (this is [[knowledge-log-prompt-surface-compaction-session-log:W-5]]'s rule, applied to a
message rather than to records). Fixing the reporter alone would have left the generator
teaching the same thing to every future author.

**The fix that made the test possible:** *"This ledger defines its other entries"* is an
observable fact; *"so this one is an omission"* is an inference. Keeping the fact and
softening only the inference repaired the defect **and** left the existing test that pins
that phrase passing — the test was using it to identify which `DefinitionGap` arm fired,
which is still true. Splitting fact from inference is what made the change cheap.

**Unlooked-for bonus:** the guarding assertion prints the whole rendered message on
failure, and the mutation run's panic output showed *"before adding 1 headings"* on a
single-entry ledger — a grammar defect that had been invisible while the test was green.
**A failing assertion that dumps the rendered string is a free proofreading pass on
message text.**

**Confirming data points:**

1. This entry (2026-08-19) — `entry_without_definition`, two surfaces, `4ffd2803`.
2. Pending: a second finding whose remedy clause asserts intent the checker cannot observe.

**Impact:** high — prevented 42 wrong edits, converted a cosmetic task into a diagnostic
fix on two surfaces, and left the real defect (citation-aware partition) filed rather than
hidden behind a silenced check.

**Promote-when:** a second diagnostic is found asserting a cause it cannot observe. At 2
datapoints, promote to CLAUDE.md as: *"A finding's remedy clause is a hypothesis about
intent. Verify it against the artifact's own stated convention before acting, and treat a
check that cannot see the harm it names as the defect."*

**Status:** validated — single datapoint, acted on and committed (`4ffd2803`).

**Index row:** | W-11 | 2026-08-19 | high | Separate a finding's count from its remedy clause — the count is measured, the remedy is an inference about intent the checker cannot observe | Obeying it would have added 42 headings to an 1100-line tracker for entries with zero citations, contradicting the convention the file documents, and then silenced the check so the false premise became permanent; the same leap was also live on the write path, teaching it to every future author | validated |
