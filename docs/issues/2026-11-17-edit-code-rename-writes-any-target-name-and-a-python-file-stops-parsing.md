---
id: d6c212a42db5987f
kind: bug
status: open
title: 'BUG: edit_code rename writes any target name, and a Python file stops parsing'
owners:
- marius
tags:
- cluster/guard-narrower-than-its-name
- albert-feedback
- edit_code
opened: 2026-11-17
severity: high
unverified: Re-run on build 325a43f86 for new_name="class" only. The cases "1x", "" and the rename back are Albert's runs on afac1bb72. Rust was not re-run.
---

# BUG: edit_code rename writes any target name, and a Python file stops parsing

## Summary

`edit_code(action="rename")` does not check that `new_name` is an identifier for the file's language. With `new_name="class"` the Python declaration becomes `def class() -> float:` and the file no longer parses. `replace` refuses a syntax-breaking body and restores the file; `rename` has no such guard. Reported by Albert (finding A-007, batch `albert-feedback-2026-11-part2`).

## Class fit

The post-edit syntax guard of `edit_code` is named for the tool's edits, but it runs after `replace` and not after `rename`. Its coverage is narrower than its name, which is the trait of this class.

## Symptom (Effect)

Python fixture `tests/fixtures/python-library`, function `duty_multiplier` in `library/pricing/duties.py`:

```
edit_code(action="rename", symbol="duty_multiplier", path="library/pricing/duties.py", new_name="class", workspace=<fixture root>)
-> status "incomplete", files_changed 1, total_edits 1   (see Notes)
disk:  4: def class() -> float:
python3 ast.parse -> SyntaxError: invalid syntax  (line 4, "def class() -> float:")
```

Albert, `afac1bb72`: `new_name="1x"` and `new_name=""` were also written (`def () -> float:`), with `status: ok`. After `class`, a rename back fails with `symbol not found: class` and a Rust-flavoured hint, so the symbol cannot be addressed again; recovery needs `edit_file` or `git checkout`. Rust control (`new_name="fn"`): rust-analyzer escapes it as `r#fn`, valid code.

## Reproduction

`new_name="class"`: 1/1 on build `325a43f86` (2026-11-17), file restored with `git checkout`. Albert: cases `class`, `1x`, empty 3/3 on `afac1bb72`.

Notes: on `325a43f86` the language server resolved no reference outside the declaration file, so the reply was `status: incomplete` with a `completeness_warning` and only the declaration file changed. The invalid name was still written and not flagged.

## Environment

Linux, Claude Code, server build `325a43f86` (8 commits behind HEAD `331d23d45`).

## Root cause

Not investigated. The Rust result suggests that the validation, where it exists, belongs to the language server.

## Evidence

- The call, the disk line and the `SyntaxError` above, 2026-11-17.
- Related, different symptoms: `docs/issues/archive/2026-08-08-edit-code-rename-under-reaches-and-reports-ok.md`, `docs/issues/2026-11-12-lsp-rename-answering-null-becomes-an-opaque-decode-error.md`, `docs/issues/2026-11-11-edit-code-rename-writes-a-stale-lsp-range-into-the-wrong-bytes-and-reports-ok.md`.

## Hypotheses tried

None.

## Workarounds

Choose a valid identifier. After a bad rename, restore with `git checkout` or `edit_file`.

## Resume

Reject empty names and names that are keywords or invalid identifiers for the language. Run the existing post-edit parse guard on every file the rename touched and restore on failure.

## References

- Ledger entry `2026-11-17-edit-code-rename-writes-any-target-name-and-a-python-file` in `docs/trackers/ledgers/albert-feedback/`.
