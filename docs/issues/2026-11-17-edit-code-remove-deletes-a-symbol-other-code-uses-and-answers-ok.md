---
id: '2c2cde8364fb9767'
kind: bug
status: open
title: 'BUG: edit_code remove deletes a symbol that other code uses and answers ok with no warning'
owners:
- marius
tags:
- cluster/unclassified
- albert-feedback
- edit_code
opened: 2026-11-17
severity: medium
unverified: Only the Python case was re-run on build 325a43f86 (the language server was cold, see the ledger entry for A-016). The Rust case is Albert's run on afac1bb72.
---

# BUG: edit_code remove deletes a symbol that other code uses and answers ok with no warning

## Summary

`edit_code(action="remove")` deletes the symbol and answers `status: ok` without a check for callers. The remaining code no longer compiles or imports. `rename` on the same fixtures already reports `files_changed` and `total_edits`, so the reference data exists. Reported by Albert (finding A-006, batch `albert-feedback-2026-11-part2`).

## Class fit

No reserved class fits: the write tool has no guard that the removed symbol is unused, and the reply does not name the condition. `cluster/unclassified` keeps that uncertainty, because the other write-tool records in the roster concern a guard that exists and is too narrow.

## Symptom (Effect)

Python fixture `tests/fixtures/python-library`: `duty_multiplier` in `library/pricing/duties.py` is re-exported by `library/pricing/__init__.py` (`from library.pricing.duties import duty_multiplier as apply_duty`).

```
edit_code(action="remove", symbol="duty_multiplier", path="library/pricing/duties.py", workspace=<fixture root>)
-> {"status":"ok","removed_lines":"4-6","line_count":3,"rel_path":"library/pricing/duties.py"}

python3 -c "import library.pricing"
-> ImportError: cannot import name 'duty_multiplier' from 'library.pricing.duties'
```

Albert's Rust case (`tests/fixtures/edit-eval-rust`, `src/remove_referenced.rs`): `referenced()` removed, `caller()` still calls it, reply `ok`.

## Reproduction

Python case 1/1 on build `325a43f86` (2026-11-17), file restored with `git checkout` afterwards. Albert: 2/2 (Rust and Python) on `afac1bb72`; a subagent saw the same.

## Environment

Linux, Claude Code, server build `325a43f86` (8 commits behind HEAD `331d23d45`).

## Root cause

Not investigated.

## Evidence

- The two calls above and the `ImportError`, 2026-11-17.
- Related, different symptom: `docs/issues/archive/2026-08-11-edit-code-cannot-remove-nonempty-module.md`.

## Hypotheses tried

None.

## Workarounds

Run `references` before every `remove`.

## Resume

`remove` checks references first and refuses with the caller list unless `force=true`, or returns `warnings: ["N references remain in M files"]` in the same reply. Add a test for each language that has a language server.

## References

- Ledger entry `2026-11-17-edit-code-remove-deletes-a-symbol-other-code-uses-and` in `docs/trackers/ledgers/albert-feedback/`.
