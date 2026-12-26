# The S2 measure reports the rows it cannot judge, and judges a gone worktree from a snapshot

Date: 2026-12-09. Size: a small change (one script, one recipe entry, one record). Status: proposed, waits for approval.

## Intent and why

`docs/research/data/2026-11-24-s2-delivery-replay/s2_live_measure.py` reads a repository's
`.codescout/usage.db` and the entry files of the checkout and its linked worktrees. It keeps a row only
when the row's `project_root` is the checkout or a linked worktree that exists at the time of the run. It
drops every other row as "another or gone project root", and the line it prints names no deliveries.

Verified on 2026-12-09 against report-poc: in the Gate 2 window, 10,414 of 29,283 rows come from roots that
are gone, and they hold 566 of the 1,360 rows that carry `deliveries_json` (42%). A reading of the same data
therefore changes when report-poc removes a worktree. A sensitivity run (gone worktrees judged as the checkout,
not the rule) moved (a) from 4 combinations at 100% to 22 combinations at 72.7%. Gate 2 cannot be ruled while
its reading depends on which worktrees exist.

Record of the reading: `runtime/residuals`, entry `2026-12-08-validation-backlog-stage-4b-hard-task-eval-non-codescout-box`
(Gate 2, ruling read 2026-12-09 08:00 UTC, and the verification below it).

## Goals

1. A row from a gone root is never dropped without being counted. A line `roots (counted binaries): ...` names, for each of
   four classes (`live`, `snapshot`, `unjudged`, `other`), the rows, the pairs and the delivery records. `other` keeps
   the text of today ("another or gone project root"): a gone root outside the repository path cannot be shown to be
   this repository's. The line counts only the rows of binaries that pass the engine check, as the measure does.
2. A gone root that has a snapshot is judged from it, and the output says so, with the snapshot date.
3. Every run saves a snapshot of each live root: the anchor map the script builds today (`path -> {(address, key)}`
   and each entry's `created` day), in `<root>/.codescout/s2-roots/`.
4. Each reading is written as a dated paragraph in the record of its gate, and the blind spot is added to the
   existing recipe entry `system/debug/2026-11-24-measure-what-the-anchored-entries-engine-delivers-by-session`.

## Non-goals

- The script does not decide. It prints classes and counts. It does not print "no ruling" on a threshold of its own.
- No new read surface for the external consumer (a `--json` for probes). Machine-readable gate fields wait for the Box v2
  entry types, and are defined once there (see Approaches).
- No change of the Gate 2 rule in `carbon-migration/2026-12-07-gate-2-on-report-poc-the-rule-is-fixed-before-its-data-is-read`.

## Anti-goals

- A reading that looks complete and is not. The unjudged share must be on the line a reader sees first.
- Judging a gone worktree as the checkout and calling it the rule. That run is a sensitivity run and is labelled so.

## Constraints

- The rule of Gate 2 was fixed before its data was read, and a first read exists. Whether the verdict counts the
  unjudged deliveries is an operator ruling, recorded in the Gate 2 decision as made after the first read. This
  change gives that ruling its numbers and decides nothing about it.
- A worktree that went before the first snapshot has no snapshot. Its rows stay unjudged. The snapshot protects
  only the roots that live at some later run.
- `usage.db` of the measured repository is read-only. The snapshot goes in that repository's `.codescout/`, which
  its own `.gitignore` already treats as local state (checked for report-poc: `.gitignore:17` `.codescout/*`).

## Approaches

- **A. Fix the instrument and keep each reading (chosen).** Snapshot plus the three-class line plus the record.
  Gives up: the external consumer gets nothing new. Change scenario absorbed: a worktree is removed between two readings.
- **B. Machine-readable gate fields on the entry.** Value, threshold and next read date as fields, read through
  `box decisions --json`. The external consumer session `consumer-1e` prefers B with A as the interim step (self-report,
  2026-12-09). Gives up now: it overlaps the typed ledgers of Box v2, which another codescout session builds, and
  would give one gate two models. Taken later, once, inside Box v2.
- **C. A new `--json` read surface for probes.** A second contract beside `READ_SCHEMA_VERSION` 1. The read-contract
  decision asks for a revisit at the second outside reader. Rejected for now.

## What is left to the builder

- The snapshot file format and name (one file per root, keyed by the resolved path).
- The wording of the three-class line, if the first line of the output keeps the window and pairs as today.
- A test: a temporary git repository with a linked worktree, one row in a root that is removed after a snapshot and
  one in a root that is removed before it. The first must be judged from the snapshot, the second counted as
  unjudged. The directory had no tests before this change; they are in `tests/test_s2_live_measure_gone_roots.py`.
- Where the instrument lives: it is in `docs/research/data/` and documented in `system/debug`; `PROBES.md` asks
  for probes in `quality/probes`. Do not make a second copy. Moving it is a separate choice for the operator.

## Calls made by the author (marked for the reader to check)

- Snapshot at every run, not on a schedule. A schedule needs a trigger that nobody owns today (`githooks` of git 2.56.1
  has no hook for a removed worktree; `post-checkout` runs at `git worktree add` only). Cost: a worktree that lives and dies between two runs is still lost.
- The unjudged class is reported with its deliveries, not only its rows, because rows without deliveries do not
  move the measure.
