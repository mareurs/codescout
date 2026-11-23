---
kind: entry
status: open
title: 'box adr check crashes with KeyError abs_path: it reads id and abs_path off a find row, and a project-scope find row carries only key and rel_path'
created: 2026-11-23
entry_kind: bug
log:
- '2026-11-23 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
status_since: 2026-11-23
---

**Summary:** `codescout box adr check` exits 1 with a Python traceback on every call, so the adr box has no working check. Found 2026-11-23 while reviewing the fix of `codescout box bugs provenance`, which died of the same cause.

**Symptom:** `codescout box adr check` ends with `KeyError: 'abs_path'` at `.codescout/scripts/adr/check.py:233` (`if _relative(row["abs_path"], root).startswith(box)` in `entries`), exit 1.

**Reproduction:** at `46fb958d3` or later, run `codescout box adr check` in the main checkout.

**Root cause:** a row of `doc.find_iter` at project scope (the derived read, commit `387bbb124` of 2026-11-20) holds exactly `key`, `kind`, `rel_path`, `status`, `title` and `updated_at`: no `id` and no `abs_path` (read with `codescout py -`, `list(doc.find_iter(filter={"rel_path": {"contains": ...}}))`). The script still assumes the old shape. By reading the script, not by running it: `check.py:231` (`row["id"]`), `check.py:234`, `check.py:215` (`key_of` on a `doc.get` result, which has no `abs_path`) and `adr/heal.py:102` (`doc["id"]`) depend on the same shape; `heal.py` is not reached while `check` crashes.

**Evidence:** the traceback above. The test `tests/test_box_adr_check.py` (lines 33 to 40) builds a fake `find_iter` that returns `{id, title, status, abs_path}` rows, so it passes against a shape the real helper no longer returns. `tests/test_box_bugs_provenance.py` had the same flaw and hid the same failure in `codescout box bugs provenance`; that verb is fixed on the branch `fix/provenance-key-20261123`.

**Fix:** read the path as `abs_path`, else `rel_path`, and name a row by `id`, else `key`, as `frictions/note.py` (`ref_of`) and `frictions/admit.py` (`key_of`) already do; give the test fake the real row shape.

**Tests added:** none yet.

**Resume:** fix `check.py` and `heal.py` with a fake that returns the real row shape, then run `codescout box adr check` once on the real checkout and read the output. Safe on the real row shape, by reading: `albert-feedback/file.py`, `frictions/note.py`, `frictions/admit.py`, `bugs/import.py`, `repoint.py`.
