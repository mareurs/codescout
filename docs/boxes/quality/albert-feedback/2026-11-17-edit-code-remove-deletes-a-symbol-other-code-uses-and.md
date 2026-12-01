---
kind: entry
status: fixed
title: edit_code remove deletes a symbol other code uses and answers ok with no warning
build: afac1bb72
closed: 2026-11-17
created: 2026-11-17
entry_kind: bug
log:
- '2026-11-17 open created codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-17 open -> known codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-17 known -> fixed codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
severity: med
status_since: 2026-11-17
surface: edit_code action remove
---

Source: Albert's batch `albert-feedback-2026-11-part2`, finding A-006, reported 2026-11-17. Severity is med; it is high for an agent that trusts `ok`, because the file no longer compiles or imports.

**Did:** Two cases on the repository's own throwaway fixtures, language server warm, each reverted with `git checkout`.

- A. Rust fixture `tests/fixtures/edit-eval-rust`, file `src/remove_referenced.rs`, which holds `referenced()` and a `caller()` that calls `referenced() + 1`: `edit_code(action="remove", symbol="referenced", path="src/remove_referenced.rs", workspace=<fixture root>)`.
- B. Python fixture `tests/fixtures/python-library`: `duty_multiplier` in `library/pricing/duties.py` is re-exported by the package `__init__` and used by `library/orders.py`: `edit_code(action="remove", symbol="duty_multiplier", path="library/pricing/duties.py", workspace=<fixture root>)`, then `python3 -c "import library.orders"` inside the fixture.

**Expected:** Before deleting, the tool refuses with the list of remaining references (and offers `force`), or succeeds with a warning such as `3 references remain in 2 files`. `rename` already reports `files_changed` and `total_edits`, so the reference data is available.

**Got:**

```
A: {"status":"ok","removed_lines":"1-3","line_count":3,"rel_path":"src/remove_referenced.rs"}
B: {"status":"ok","removed_lines":"4-6","line_count":3,"rel_path":"library/pricing/duties.py"}
   ImportError: cannot import name 'duty_multiplier' from 'library.pricing.duties'
```

Case A leaves `caller()` calling a function that no longer exists. Case B breaks the import of the whole package. Neither reply mentions callers.

**Repro:** 2/2 (a subagent saw the same in a separate run).

**Re-check 2026-11-17 (server build `325a43f86`):** reproduces for the Python case (`remove` answered `ok`, then `ImportError: cannot import name 'duty_multiplier'`). The Rust case was not re-run. Filed as `docs/issues/archive/2026-11-17-edit-code-remove-deletes-a-symbol-other-code-uses-and-answers-ok.md`.

**Fixed:** 2026-11-17 at `7eab3a15d` (patch-id `f9c0fb70b38f`), as a warning and not a refusal. After a removal, a textual sweep adds `remaining_references` and a `warning` when a source file still names the symbol. Issue: `docs/issues/archive/2026-11-17-edit-code-remove-deletes-a-symbol-other-code-uses-and-answers-ok.md`. The report builder is unit-tested; the wiring in `do_remove` needs a language server and was read, not run.

**Verified live:** 2026-11-17 on server build `60382d8d6`, Python fixture: `remove` answered `ok` with `remaining_references` naming `library/pricing/__init__.py` line 9 and a `warning`. This supersedes "read, not run" above for the Python case; the Rust case was not run.

**Cost:** The agent must remember to run `references` before every removal. The breakage shows up at the next build or import, not at the edit.

**Known?** No. Related, different symptom: `docs/issues/archive/2026-08-11-edit-code-cannot-remove-nonempty-module.md`.

**Idea:** `remove` checks references first and refuses with the caller list unless `force=true`, or returns `warnings: ["N references remain in M files"]` in the same reply.
