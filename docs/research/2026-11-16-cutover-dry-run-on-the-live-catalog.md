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

## Related

Session log `abff63149e3c24e8` (F-14, F-31), E2 state doc `82be9a55b2fe0746`, the manual page `docs/manual/src/concepts/artifact-cutover.md`, open bugs `4f4b90618909a5e2` and `056847ab0ed7d3e9` (Plan D residuals).
