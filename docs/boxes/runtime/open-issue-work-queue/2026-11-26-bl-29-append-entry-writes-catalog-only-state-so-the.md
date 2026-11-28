---
kind: entry
status: done-archived
title: 'BL-29: append_entry writes catalog-only state, so the committed snapshot drifts'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-29
**Task:** append_entry writes catalog-only state, so a tracker's committed rendered snapshot silently drifts from its live rows — tool says success, git says clean, row is in neither
**Status:** done-archived
**Phase:** 1
**Bug:** [[2026-08-16-append-entry-leaves-the-rendered-snapshot-stale-with-no-signal]]
**Next:** CLOSED — bug [[2026-08-16-append-entry-leaves-the-rendered-snapshot-stale-with-no-signal]] is `mitigated` and archived (2026-08-16-append-entry-leaves-the-rendered-snapshot-stale-with-no-signal.md). Row was `partial`; the bug file is authoritative. Four commits on origin per the session that did the work.
**Status note:** **done-archived** 2026-09-13 — bug `879b1b18243f20b2` is `mitigated` + archived. Prior detail retained: **partial** (`99aaf83f` + `6ff00eee` + `0dbfd0ee`): drift reported at write time and by `doctor`; hamsa reconciled; gate discriminates by **majority coverage** (`body_keeps_snapshot`); **0 trackers adrift**. `a1ca3baa` made the row-splice path reachable on params-backed ledgers at all; option 2 (re-render) now measured **unsafe** — 42 of 76 rows would lose 6,878 characters of hand-written status prose

### BL-29 — append_entry writes catalog-only state, so the committed snapshot drifts

**Valid:** conditional — `append_entry` writes the body snapshot itself, rather than reporting that it is stale

**Re-checked 2026-09-18 — has NOT fired, but the PREMISE MOVED and that is the half worth
recording.** `append_entry` can now write into the body itself: `index_row` (both-or-neither
with `index_after_line`, or placed against the artifact's declared `snapshot_anchor`) rides
the same `fs::write` as the section and the high-water mark. So the *writing* capability
exists. What has not happened is the **substitution** this condition names: the reporting
path is untouched, still emitting `snapshot_missing` + `snapshot_hint` and telling the
caller to patch the body via `body_edits`. Writing was added BESIDE reporting, not in place
of it, so the `rather than` is unsatisfied and the entry stands. Worth stating explicitly
because a reader checking only *"can append_entry write the body?"* would answer yes and
retire this entry on a question it does not ask.

**Re-checked 2026-10-01 — has NOT fired.** Same state at the bytes. `append_entry` still reports:
`snapshot_missing` plus `snapshot_hint` (`src/librarian/tools/append_entry.rs:431-440`). It writes
only beside that report — `src/librarian/catalog/augmentation.rs:917-919` drops the new id from
`snapshot_missing` only when the caller passed `index_row`. Without one, the report is still the
whole answer.

***The previous condition was a transcription artifact, withdrawn 2026-09-12.*** It read *"until the
snapshot gate reaches majority coverage"* — an event that had already happened before the sentence
it was copied from was written. The chain is short and entirely in the record: `0dbfd0ee`
(2026-08-16) made the gate require majority coverage, its subject being *"snapshot drift needs
MAJORITY coverage, not one anchored id"*, and `af2508b4` the same day recorded that fix while
correcting this entry's own false positive on `provenance-subsystem`. Two days later `0d101eb8`
wrote the status line below — *"the gate still needs majority coverage"* — describing what the gate
now **requires**. On 2026-09-01 `40c53197` declared decay classes for thirteen undeclared entries
and transcribed that clause as a conditional, noting *"its own status line names it"*. **The
transcription inverted the verb:** a present-tense description of what the gate demands became a
future event this entry was waiting on, which is why no reader could check it. That commit invited
precisely this correction — *"the reasoning is written at the declaration so a later reader can
overrule it rather than inherit it as settled"*.

The re-declaration names what is actually still owed. `append_entry` and `update_entry` **report**
staleness — they return `snapshot_missing` and `snapshot_stale`, telling the caller the committed
table now disagrees with the catalog — and the caller writes the body by hand afterwards. Until
that write is done for them, params remain canonical in a machine-local, git-ignored database and
the committed snapshot goes stale on every unaccompanied append, which is this entry's claim
verbatim. Declared 2026-09-01, re-declared 2026-09-12.
**open** — partial: drift is reported at write time and by `doctor`, and no tracker on this machine is adrift.

**The gate HAS majority coverage.** `body_keeps_snapshot` (`src/librarian/catalog/augmentation.rs`) implements it — `claimed.intersection(in_body).count() * 2 > claimed.len()` — shipped in `0dbfd0ee` (2026-08-16), with its input narrowed from `body_claimed_indices` to `body_snapshot_row_indices` on 2026-08-28. The previous wording of this line, *"the gate still needs majority coverage"*, described what the gate **requires** and reads as an outstanding requirement. It is the exact sentence `40c53197` transcribed into the conditional [[2026-11-26-bl-74-bl-29-s-validity-condition-names-an-event-no-reader:BL-74]] withdrew, so it is **replaced rather than re-worded**: leaving it in place leaves the generator, and the next reader re-transcribes it identically.

#### What `a1ca3baa` discharged, and what is still owed

Measured 2026-09-12 against tree `408709ea`. Params figures are from the catalog (machine-local); body figures from the committed file. Re-derive by rendering `augmentation.render_template` against `params.tasks` and diffing the Status cell against the snapshot block (lines 43–120 of this file).

**Discharged — the row-splice path is reachable at all.** Before `a1ca3baa`, a params-backed ledger could not have the server write its snapshot row *under any arguments*: `index_row` / `index_after_line` were parsed, accepted and dropped on the params branch, returning `Ok` with an allocated id and no diagnostic. This entry's own remedy was therefore unreachable on exactly the tracker class this entry is about, and nothing said so. The append that added BL-73…BL-76 took that path; the rows were hand-written afterwards, which this file already records as *"BL-29 demonstrated, not a lapse"*. `append_entry` now writes the params row, the `### BL-N` section and the index row in one transaction, and drops the just-written id from `snapshot_missing`.

**Still owed — the unaccompanied append.** An append omitting those five fields still leaves the snapshot behind, and nothing obliges a caller to pass them. That is this entry's claim, unchanged.

**Option 2 ("re-render on write") is NOT safe today, and the measurement inverts its premise.** The augmentation carries a whole-table `render_template` (`{% for t in tasks %}`), so the operation it names is a **block replacement**, not a row splice — a different shape from what `a1ca3baa` wired. Rendering it against today's params:

| quantity | value |
|---|---|
| rows in `params.tasks` | 76 rows |
| rows carrying a `status_note` field | 28 rows |
| rows whose Status cell a re-render would change | **42 rows** |
| of those, rows that would lose text | **42 rows** |
| hand-written status prose destroyed | **6,878 characters** |

The Task column diverges as well but costs far less — 39 of 76 rows differ, 303 characters lost — so the damage is concentrated in Status, where **48 rows carry no `status_note` field at all** for the body's text to live in. This row's own cells were reconciled on 2026-09-12 as a worked demonstration: `update_entry` set `status_note`, which returned `snapshot_stale` naming this very row, and the body was then brought to match.

Worst single row is [[2026-11-26-bl-44-a-params-row-can-drift-out-of-sync-with-its-body:BL-44]] at 2,038 → 7 characters (`dropped`); BL-29's own row goes from four clauses and three commit citations to `partial`. **So for the Status column the canonical store is currently the BODY, and params is 6,878 characters behind — the drift runs opposite to this entry's claim.** Re-rendering today would execute the [[2026-11-26-bl-42-data-repair-rows-live-in-a-body-and-in-no-params-row:BL-42]] data-loss class (body-only content with no params field to hold it) deliberately, on 42 rows.

**Sequencing that follows.** Option 2 needs a backfill first — every rendered cell into `status_note`, verified by a render-and-diff reaching zero differing rows — before any re-render is wired. That backfill is precisely the wholesale-params-write hazard `CLAUDE.md` names, so it goes through `update_entry` per row, never a rebuilt array.

**A third option the fix surfaced, the cheapest — and its blocker cleared.** The server already holds everything an unaccompanied append needs: `render_template` for the row shape, `body_snapshot_row_indices` for where the rows are, and the new params row itself. Defaulting `index_after_line` to the last snapshot row would let the server write the row with **no caller cooperation** — closing the unaccompanied case without a whole-block re-render and without the backfill. This paragraph called that blocked on `body_snapshot_row_indices` having no notion of which table a row belongs to, so *"the last snapshot row"* was not computable. **That bug is fixed and archived** (`docs/issues/archive/2026-09-12-body-snapshot-row-indices-counts-rows-from-unrelated-tables.md`): `snapshot_block_range` (`src/librarian/catalog/augmentation.rs:1293`) returns the block's span, `snapshot_block_last_line` (`:1334`) projects its tail, `snapshot_rows_in_declared_block` (`:2104`) narrows the coverage set, and all three consumers are wired — while this ledger declares the `snapshot_anchor` they key on. The option is **unblocked and unbuilt**; the citation above is also repointed, having named the pre-archive path.

**Condition checked 2026-09-15 — it has NOT fired, published as a denominator rather than left silent.** `librarian(action="doctor")`'s `entry_conditional_past_due` surfaced this row at exposure 7, asking whether `append_entry` now writes the body snapshot itself. It does so only when the caller passes `index_row` / `index_after_line` (`a1ca3baa`), and `85642b1b` the same week added `restore_section_after_failed_commit` to that same accompanied path — hardening it against a commit failure landing after the bytes are on disk, not extending it to callers who pass nothing. An append omitting those fields still leaves the snapshot behind, so **the conditional stands unchanged.** What moved is the blocker above, not the condition, and only re-reading both tells them apart — an age-only scan returns this row either way.
