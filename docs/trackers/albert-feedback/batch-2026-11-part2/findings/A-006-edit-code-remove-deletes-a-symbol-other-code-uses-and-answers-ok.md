# A-006 — `edit_code(action="remove")` deletes a symbol that other code uses and answers `ok` with no warning

- **Kind:** bug
- **Severity:** med (high for an agent that trusts `ok`: the file no longer compiles or imports)
- **Surface:** `edit_code` (action `remove`)
- **Date:** 2026-11-17
- **Build:** afac1bb72

**Did:** two cases on the repository's own throwaway fixtures, language server warm (a rename had just worked in the same project), each reverted with `git checkout` afterwards.

A. Rust fixture `tests/fixtures/edit-eval-rust`, file `src/remove_referenced.rs`, which holds `referenced()` and a `caller()` that calls `referenced() + 1`:
`edit_code(action="remove", symbol="referenced", path="src/remove_referenced.rs", workspace=<fixture root>)`

B. Python fixture `tests/fixtures/python-library`: `duty_multiplier` in `library/pricing/duties.py` is re-exported by the package `__init__` (`from library.pricing.duties import duty_multiplier as apply_duty`) and used by `library/orders.py`:
`edit_code(action="remove", symbol="duty_multiplier", path="library/pricing/duties.py", workspace=<fixture root>)`, then `python3 -c "import library.orders"` inside the fixture.

**Expected:** the tool is symbol-level and language-server-aware, so before deleting it either refuses with the list of remaining references (and a `force` parameter), or succeeds with a warning such as `3 references remain in 2 files`. `rename` on the same fixtures already reports `files_changed` and `total_edits`, so the reference data is available to the tool.

**Got:**

```
A: {"status":"ok","removed_lines":"1-3","line_count":3,"rel_path":"src/remove_referenced.rs"}
B: {"status":"ok","removed_lines":"4-6","line_count":3,"rel_path":"library/pricing/duties.py"}
   ImportError: cannot import name 'duty_multiplier' from 'library.pricing.duties'
```

Case A leaves `caller()` calling a function that no longer exists. Case B breaks the import of the whole package. Neither reply mentions callers.

**Repro:** 2/2, measured 2026-11-17 (a subagent saw the same in a separate run).

**Measured:** 2026-11-17: both calls above, then the `import` in case B, output read.

**Root cause:** not investigated.

**Evidence:** quoted above.

**Cost:** the agent must remember to run `references` before every removal; nothing prompts it. The breakage shows up at the next build or import, not at the edit.

**Known?** No. Related, different symptom: `docs/issues/archive/2026-08-11-edit-code-cannot-remove-nonempty-module.md`.

**Idea:** `remove` checks references first; refuse with the caller list unless `force=true`, or return `warnings: ["N references remain in M files"]` in the same reply.
