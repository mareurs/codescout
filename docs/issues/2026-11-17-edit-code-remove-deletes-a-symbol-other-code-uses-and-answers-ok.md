---
id: '2c2cde8364fb9767'
kind: bug
status: fixed
title: 'BUG: edit_code remove deletes a symbol that other code uses and answers ok with no warning'
owners:
- marius
tags:
- cluster/unclassified
- albert-feedback
- edit_code
closed: 2026-11-17
opened: 2026-11-17
severity: medium
unverified: Checked live for the Python case only. The Rust case (a caller in the same file) was not run. The sweep is textual, so it can name an unrelated symbol of the same name, and it skips names shorter than 4 characters. The fix warns; it does not refuse.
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

Fixed by `7eab3a15d` as a warning, not a refusal. See Fix.

## Fix

After the write, `do_remove` (`src/tools/symbol/edit_code.rs`) sweeps the project for the removed name (`text_sweep`, all files, the edited one too). `remove_leftover_report` turns the matches into `remaining_references` and a `completeness_warning` when at least one source file still names the symbol; the text is also placed in `warning`, which the compact form prints. Documentation and config mentions do not trigger it. `status` stays `ok`. This is the second option of the finding's Idea (a warning in the same reply).

## Fix provenance

- **SHA:** `7eab3a15d` (`experiments`)
- **patch-id:** `f9c0fb70b38f234191e492a3555791fbb996d24c`

The same commit fixes eight other findings of Albert's batch.

## Tests added

Two tests in `src/tools/symbol/tests.rs`: `a_removal_that_leaves_a_source_mention_is_reported_incomplete` (failed against the stub, measured 2026-11-17) and the control `a_removal_whose_only_mentions_are_documentation_is_not_incomplete`. No test runs `do_remove` with a language server.

## Verified live

2026-11-17 on server build `60382d8d6`, Python fixture `tests/fixtures/python-library` (restored with `git checkout` afterwards): `edit_code(action="remove", symbol="duty_multiplier")` answered `status: ok` with `remaining_references` naming `library/pricing/__init__.py` line 9 (`from library.pricing.duties import duty_multiplier as apply_duty`) and a `warning` and `completeness_warning` that name that file. The Rust case was not re-run.

## References

- Ledger entry `2026-11-17-edit-code-remove-deletes-a-symbol-other-code-uses-and` in `docs/trackers/ledgers/albert-feedback/`.
