---
id: '9128c351f4a8bc46'
kind: research
status: active
title: 'Cutover dry run on the live catalog (2026-11-16): what would move, what could not'
owners:
- marius
tags:
- identity
- cutover
- measurement
---

# Cutover dry run on the live catalog (2026-11-16)

Written 2026-11-16. This is a measurement, not a plan. It answers one question: if the operator ran the cutover window today, how much of what only the old catalog holds would move into committed files?

## Method

- The old catalog is the machine-global `catalog.db` (540 MB, with a live 10 MB `-wal`, because servers hold it open). A consistent copy was taken with `sqlite3 -readonly <catalog.db> ".backup <copy>"` into `/dev/shm/cutover-dryrun-20261116/` (tmpfs, 63 GB free). The live file was only read.
- Command: `codescout cutover plan --old-db <copy>` from the main checkout, with the release binary built at `2ba630e05`. The plan read `HEAD` = `0e53e96ab`. It ran from 16:06:19 to 16:06:37 UTC (19 s). History was complete. No `--old-root` was given.
- `plan` wrote nothing: no report file beside the old catalog, no `.codescout/derived.db`, no tracked file changed (checked after the run).
- The full report (26,244 lines) is kept in the git-ignored `.superpowers/sdd/2026-11-16-cutover-dry-run/plan-report-0e53e96ab.md` of the main checkout. The plan is a function of `HEAD` and the catalog, so every number below belongs to `0e53e96ab`.

## Result

| Class | Rows in scope | Moved | Already exported | Skipped | Unrecoverable |
|---|---|---|---|---|---|
| params entries | 541 | 0 | 0 | 122 | **419** |
| params outside entries | 85 | 0 | 0 | 0 | 24 |
| augmentation shapes | 41 | 15 | 5 | 1 | 21 |
| events | 7157 | 0 | 0 | 7116 | 41 |
| observations | 38 | 0 | 0 | 3 | 35 |
| manual links | 10 | 5 | 0 | 0 | 5 |
| entry citations from tool calls | 13 | 0 | 0 | 13 | 0 |
| renames | 71 | 4 | 0 | 0 | 67 |
| citations | 13096 | 2004 | 0 | 6503 | 4589 |

Other rows in the catalog: 5132 belong to other roots, and 6 to worktrees.

Reasons, in the tool's own words, as far as I read them:

- **params entries:** all 419 unrecoverable ones are "frozen: code names its path" (the ledger file is named in code, so the tool will not edit it). The 122 skipped say "entry exists; fields not in text".
- **events:** 7116 skipped = 7032 `field_patch` ("git history of the file holds it") + 72 ("the worktree overlay is removed") + 9 ("the frontmatter holds it") + 3 ("not a single-writer document"). The 41 unrecoverable = 23 "document not in HEAD", 1 outside the key space, 17 frozen.
- **observations:** 35 unrecoverable = 20 "document not in HEAD" + 15 frozen. 3 skipped as "not a single-writer document".
- **manual links:** 5 written as relation lines; the other 5 are frozen.
- **renames:** 4 renamed. Of 67 unrecoverable, 54 are "key collision" (the same family as session-log entry F-14: duplicate keys such as `docs/SECURITY.md` and `docs/manual/src/concepts/security.md`) and 13 are frozen.
- **citations:** 1050 are "ambiguous: several documents qualify". I did not total the rest of the 4589; the sampled reasons are mostly frozen files.
- **augmentation shapes:** 15 sidecars written and stamped, 5 already equal; the unrecoverable ones are mostly frozen.
- The report ends with a per-document list of rows that have no committed home (for example `docs/trackers/legibility-backlog.md`: `field_patch` 16, `params_entry` 106). That list is the shortest view of what is at risk.

## What it means

- A real export today would move a small part of the old-catalog-only facts. The largest group that cannot move is 419 params entries, all behind "frozen: code names its path".
- Whether to unfreeze (change the code that names those paths, or extend `.codescout/key-space.toml`) or to accept the loss is the operator's decision. I did not read the manual section "Frozen files" for the supported way, and I did not test an unfreeze.
- The window needs every codescout process stopped (side files beside the old catalog refuse the tool), so the dry run used a copy. Run it on a fresh copy again before any real window.

## Limits

- One run, one `HEAD`, one machine. The counts will change as `HEAD` and the catalog change.
- "Unrecoverable" is the tool's label. I did not check any single row by hand.
- I read the opening 175 lines, the section starts and samples of the report, not all 26,244 lines.

## Freeze cost, measured 2026-11-17

The operator asked whether the frozen facts are lost or already in the files. This section answers it with a second pair of runs.

**Method.** A throwaway build at `76ee35810` added one env switch to `CodeRefs::frozen` (`src/librarian/cutover/code_refs.rs`). With `CS_SPIKE_NO_CODE_FREEZE` set, a file is never frozen because code names it. The dot-directory and mdBook freezes stayed on. The same binary ran `cutover plan --old-db` on the same snapshot, from the main checkout, once without the switch (base) and once with it. `HEAD` was `76ee35810` before, between and after the runs. The patch was never committed, and the worktree was removed with `scripts/worktree-remove.sh`. Reports and the patch are in `.superpowers/sdd/2026-11-16-cutover-dry-run/` (`plan-report-76ee35810-base.md`, `plan-report-76ee35810-no-code-freeze.md`, `spike-freeze-off.patch`).

| Class | Base: moved / exported / skipped / unrecoverable | No code freeze | What the freeze costs |
|---|---|---|---|
| params entries | 0 / 0 / 122 / 419 | 38 / 0 / 382 / 121 | 38 sections |
| params outside entries | 0 / 0 / 0 / 24 | 0 / 0 / 0 / 24 | nothing |
| augmentation shapes | 15 / 5 / 1 / 21 | 16 / 24 / 1 / 1 | 1 sidecar written; 19 more already equal |
| events | 0 / 0 / 7116 / 41 | 0 / 0 / 7133 / 24 | nothing (the 17 become skipped) |
| observations | 0 / 0 / 3 / 35 | 0 / 0 / 18 / 20 | nothing (the 15 become skipped) |
| manual links | 5 / 0 / 0 / 5 | 10 / 0 / 0 / 0 | 5 relation lines |
| renames | 4 / 0 / 0 / 67 | 4 / 0 / 0 / 67 | nothing (renames use their own `named by code` check) |
| citations | 2002 / 0 / 6512 / 4594 | 4036 / 0 / 6512 / 2500 | 2034 citation rewrites |

**Findings.**

- The freeze costs much less than 419 entries. Unfrozen, 260 of the 298 frozen-and-recoverable params entries become `Skipped` with "entry exists; fields not in text", and `trackers apply` drops a `Skipped` item the same way as an `Unrecoverable` one (`src/cli/trackers.rs`, `CatalogCheck::dropped`). Only 38 entries gain a section.
- The cutover never adds missing fields to an entry section that already exists (`src/librarian/cutover/entries.rs:400-407`). So, with or without the freeze, 382 params entries would lose the fields the check did not find in their text. This loss does not depend on the freeze. I did not check whether those fields are in the text in another shape, such as an Index table row, which the check does not count.
- 121 params entries stay unrecoverable as "entry id is not a token". The freeze does not cause them.
- Events and observations gain nothing from an unfreeze: the frozen ones become "not a single-writer document" or similar `Skipped` items.
- The real gains are 38 entry sections, 5 manual links, 1 sidecar (plus 19 shapes that are already equal), and 2034 citation rewrites. I did not check how `trackers apply` treats a citation that the cutover left in its old form.

**Limits.** One pair of runs, one `HEAD`, one snapshot from 2026-11-16. The switch removes every code-mention freeze, including the real readers (`scripts/measure/judge.py:270`, `.codescout/requirements.toml:20`), so the gains above are an upper bound.

## Missing fields, measured 2026-11-17

The question: the cutover reports 382 params entries as "entry exists; fields not in text". Are those fields lost, or does the file hold them in a shape the check does not count?

**Method.** A read-only Python probe (`.superpowers/sdd/2026-11-16-cutover-dry-run/missing_fields_probe.py`) read the params rows from the same snapshot and the tracker files at `HEAD`. It re-applied the cutover's rule (`missing_fields` and `line_says` in `src/librarian/cutover/entries.rs`: the `params-entry` block, or one prose line, not a heading or `**Valid:**` line, that holds the key name case-sensitively and the value). It found the same 382 entries in 17 trackers, which cross-checks the replica. Then it classified each strictly missing field by looser rules, in this order: the value is in the entry's own section in any shape (heading included, case and `*`, `_`, backticks ignored, the first 60 characters of a long string); the value is in an Index table row that holds the entry's id; the value is elsewhere in the file; the value is absent. The 17 trackers are byte-identical at `76ee35810` and `20f561b28`. Output: `missing-fields-76ee35810.txt` beside the probe.

| Class | Fields |
|---|---|
| In an Index row of the entry | 926 |
| In the entry's own section, in another shape | 838 |
| Elsewhere in the file | 111 |
| Absent from the file | **524** |
| Total strictly missing | 2399 |

**Findings.**

- 1875 of 2399 strictly missing fields (78%) are in the file in another shape. The strict rule is the cause: `**Status:** open` does not hold the key `status` (case), and a title lives in the heading, which the rule skips. Short fields such as `status` (2 of 246 absent), `date` (1 of 108), `phase`, `author`, `priority` and `severity` (0 absent) are safe.
- 524 fields are absent from the file. They are mostly long free-text fields that only the params held: `next` (56 of 56, all in `open-issue-work-queue.md`), `evidence` (37 of 41), `notes` (34 of 37), `detail` (30 of 30), `title` (42 of 155), `task` (34 of 118), `summary` (27 of 70), `prediction` (22 of 47), `move` (21 of 47), `prompt_gap` (20 of 27), `eval_gate`, `note`, `home`, `sites` (all absent).
- By tracker, the most absent fields are in `prompt-hamsa-audit-log.md` (115), `provenance-subsystem.md` (77), `open-issue-work-queue.md` (67), `tool-usage-patterns.md` (55), `claim-decay.md` (45) and `structural-debt-refactor.md` (44). `review-catches.md` (0 of 581) and `fable-tuning-findings.md` (0 of 90) lose nothing.
- A sample of 40 absent fields is in the output file. They are real content, for example the `next` field of [[2026-11-26-bl-7-write-scope-denial-should-name-approve-write:BL-7]] ("DONE 2026-08-16 in fe7732e2. The bug's title was wrong ...").

**Limits.** The loose rule matches a prefix of 60 normalised characters, so a field reworded in the text counts as absent, and a short value that occurs by chance counts as present. "Elsewhere in the file" (111) does not prove the text belongs to that entry. One snapshot, one `HEAD`.

## Cutover change measured, 2026-11-17

The plan `docs/superpowers/plans/2026-11-17-cutover-fields-into-existing-sections.md` (branch `cutover-fields-20261117`) makes `cutover` write the fields that a defined entry's section lacks into a `params-entry` block, and relaxes the held rule (P-3). Task 3 of that plan measured it.

**Method.** Two release binaries, one from the branch base `9e59750ea` and one from the branch tip, ran `cutover plan --old-db` from the main checkout on a copy of the catalog snapshot (the first snapshot had a non-empty `-shm` file, so the tool refused it; the copy was taken with `.backup` and converted out of WAL mode). `HEAD` of the main checkout was `93416e385` before, between and after both runs. Reports: `.superpowers/sdd/2026-11-16-cutover-dry-run/plan-report-93416e3-base2.md` and `...-fields-new.md`. Probe: `missing_fields_probe_p3.py` and `missing-fields-p3-93416e3.txt` beside them.

**Result.** Only the `params_entry` row changed. The other eight classes and the rows in scope are identical.

| `params_entry` | moved | already exported | skipped | unrecoverable |
|---|---|---|---|---|
| base | 0 | 0 | 122 | 419 |
| new | 104 | 18 | 0 | 419 |

- The 122 skipped entries are now 104 `moved` (a block is written) and 18 `already exported` (the P-3 rule finds their fields in the file).
- The 419 frozen entries stay `unrecoverable`, as ruled in P-5.
- Under the P-3 rule, 364 entries (2036 fields) are still strictly missing, against 382 entries (2399 fields) under the old rule. `status` duplicates fell from 246 to 154, and `title` duplicates from 155 to 57 (363 fields removed in all).
- No section already holds a `params-entry` block (P-4 count 0).
- Of the 524 fields that occur nowhere in their file, 91 lie in trackers that the plan reaches (the blocks carry all of them), and 433 lie in frozen trackers. `trackers apply` still drops the 433 unless the code that names those trackers is repaired before `export`.
- P-7 (the `closed` date of a migrated entry becomes the cutover date): 25 moved defined entries have a status that I count as terminal (`done`) and no stated closed date; 36 with a wider word list (`dropped`, `accepted`, `done <date>`). No migration mapping exists for these trackers, so the word list is a best effort; I did not run `trackers apply`.

## Held rule: whole token for every key, measured 2026-11-17

Bug `ac28a5ffd0da4bdc` showed that an exact-case key held a text value when the value was a substring of the line (`highest` held `high`). Commit `325a5844c` makes the rule a whole-token rule for every key. Plan P-3 had kept the substring rule on purpose, so the change was measured first.

**Method.** A fresh `.backup` copy of the live catalog (converted out of WAL mode). Two release binaries, one from `3cf62ee44` (before) and one from `325a5844c` (after). Both ran at the same `HEAD`, `a66ee6aec`, which was unchanged before, between and after the runs. First `cutover plan`, then `cutover export` in two scratch worktrees at `a66ee6aec` (`--old-root` the main checkout).

**Result.** The two plan reports are byte-identical (3,142,615 bytes each, `params_entry` 104 moved, 18 already exported, 0 skipped, 419 unrecoverable). The two `export` runs each changed 433 files and wrote 104 `params-entry` blocks, and `diff -r` between the two trees found no difference. On this catalog the new rule writes exactly what the old rule wrote. The change matters only for inputs that the live catalog does not hold.

**What this does not show.** The part of the bug that remains is untouched: a key and a value that stand far apart in one line still count as held. Closing it needs the stricter `key: value` line shape. That would hold fewer fields and is a separate decision. Reports: `.superpowers/sdd/2026-11-16-cutover-dry-run/plan-report-a66ee6aec-wholetoken-base.md` and `...-new.md`.

## Related

Session log `abff63149e3c24e8` (F-14, F-31), E2 state doc `82be9a55b2fe0746`, the manual page `docs/manual/src/concepts/artifact-cutover.md`, open bugs `4f4b90618909a5e2` and `056847ab0ed7d3e9` (Plan D residuals).
