---
id: '84b8087754e20965'
kind: bug
status: fixed
title: albert-feedback file finds no friction duplicates, because its reader points at a folder that does not exist yet
owners:
- marius
tags:
- cluster/selector-narrower-than-its-population
- boxes
closed: 2026-11-21
opened: 2026-11-21
owner: marius
severity: medium
unverified: 'CLEARED 2026-11-21. Was: the verb was not run end to end; the fix was checked through candidates() on the real catalog, not by filing an entry.'
---

# BUG: albert-feedback file finds no friction duplicates, because its reader points at a folder that does not exist yet

## Summary

`codescout box albert-feedback file` searches the frictions for duplicates under `docs/boxes/quality/frictions/` (`FRICTIONS_DIR`, `.codescout/scripts/albert-feedback/file.py:27`). That folder does not exist. The 16 friction records and their evidence files are still in `docs/trackers/frictions/`, because the migration that would move them has not run. So the verb returns no friction candidates and reports no error.

## Class fit

The selector `rel_path contains docs/boxes/quality/frictions/` is narrower than the population it names, which is every friction record. It runs to completion and returns a well-formed empty candidate list. Nothing marks the excluded records, so a zero reads as "no duplicate" rather than "not looked at". It differs from the other members because the selector was correct for a planned future layout and became wrong only because the migration that creates that layout is blocked.

## Symptom (Effect)

An agent that files a friction through `codescout box albert-feedback file` gets candidate bugs but never candidate frictions. It may then file a duplicate of an existing `FR-N` entry, with status `open` instead of `known`.

## Reproduction

Read-only, through the same selector the verb uses (`codescout.doc.find_iter(filter={"rel_path": {"contains": FRICTIONS_DIR}})`), run on 2026-11-21:

```
codescout call doc '{"action":"find","filter":{"rel_path":{"contains":"docs/boxes/quality/frictions/"}},"limit":50}'   -> count 0
codescout call doc '{"action":"find","filter":{"rel_path":{"contains":"docs/trackers/frictions/"}},"limit":50}'           -> count 18
```

`ls -d docs/boxes/quality/frictions` -> `No such file or directory`. The verb itself was not run, because it writes an entry.

## Environment

`experiments` at `29fe4d447`, installed codescout 0.15.0, Linux.

## Root cause

Commit `39346472c` switched the reader to the migration target in the same change as the rename `b8e4528f6` (an operator decision given to session `192a36bd`). The migration `apply` then refused twice with exit 2 (old catalog side files, per that session), so the target folder was never written. The mapping is at `.git/tracker-migration/frictions.toml` (uncommitted, inside `.git/`).

## Evidence

The two counts above; `FRICTIONS_DIR` at `.codescout/scripts/albert-feedback/file.py:27` and its use at line 150. The state of the migration is the answer of session `192a36bd` to an `ask_session` question on 2026-11-21; I did not read its refusal JSON.

## Hypotheses tried

N/A. The selector and the folder were read directly.

## Fix

The reader searches both folders until the frictions migration runs: `FRICTIONS_DIR` (the migration target, kept by name because a horizon entry cites it) and `OLD_FRICTIONS_DIR = "docs/trackers/frictions/"`. `NOT_ENTRIES` also skips `frictions.md` (the old ledger) and `statistics.md`, which sit beside the evidence files. When the migration has run, `OLD_FRICTIONS_DIR` finds nothing and can be removed.

Live check on the real catalog (2026-11-21, read-only, `candidates()` called from a `codescout py` script): the title of [[2026-11-10-references-blames-a-warming-index-when-the-name-only-matches:FR-1]] finds `docs/trackers/frictions/references-zero-warning-blames-a-warming-index.md` (7 shared words); the title of the old ledger finds nothing.

## Fix provenance

- **SHA:** `1dda18052` (`experiments`)
- **patch-id:** `61472f8570a9`

## Tests added

In `tests/test_box_albert_feedback_file.py`:

- The fake's `find_iter` returns only the friction rows whose path holds the folder a find names. Before, it returned every friction row for any find that mentioned "frictions", which is why no test could see this bug.
- `test_a_friction_still_in_the_old_folder_is_a_candidate`: failed before the fix with `candidates: none`.
- `test_a_friction_in_the_migrated_folder_is_a_candidate`.
- `test_the_old_ledger_and_its_statistics_are_not_candidates`: failed after the first step of the fix with `frictions.md` listed.

`./scripts/gate.sh` green on the shared checkout with the fix in the working tree (FMT, CLIPPY, LEAN, DEFAULT and PYTHON_LIGHT exit 0; 47 tests in the file).

## Superseded 2026-11-21 (the old-folder search)

The frictions migration ran. After it, `docs/trackers/frictions/` still found 17 rows: the 16 evidence files and `statistics.md`. So `OLD_FRICTIONS_DIR` did not become empty. A hit there would list a friction twice, beside its entry in the collection. The fix above is therefore replaced: `candidates` searches `FRICTIONS_DIR` alone, and `OLD_FRICTIONS_DIR` and the extra `NOT_ENTRIES` names are removed.

- **SHA:** `f1f4f2a58` (`experiments`)
- **patch-id:** `7eecbf698521`
- **Tests:** `test_a_friction_still_in_the_old_folder_is_a_candidate` became `test_an_evidence_file_in_the_old_folder_is_not_a_candidate`. `test_the_old_ledger_and_its_statistics_are_not_candidates` was deleted, because the ledger is gone and the folder is no longer searched.

## Workarounds

Search `docs/trackers/frictions/` by hand before filing a friction through the verb.

## Resume

Found and fixed by session 764cde1f on 2026-11-21. Not archived: archiving re-mints the id, which the frictions box design cites.

## References

- `.codescout/scripts/albert-feedback/file.py`
- `b8e4528f6`, `39346472c`
- `docs/superpowers/specs/2026-11-15-tracker-migration-design.md`
