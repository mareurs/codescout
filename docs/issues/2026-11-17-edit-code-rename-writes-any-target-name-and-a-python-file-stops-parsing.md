---
id: d6c212a42db5987f
kind: bug
status: fixed
title: 'BUG: edit_code rename writes any target name, and a Python file stops parsing'
owners:
- marius
tags:
- cluster/guard-narrower-than-its-name
- albert-feedback
- edit_code
closed: 2026-11-17
opened: 2026-11-17
severity: high
unverified: 'Checked live for python class and 1x only. The post-edit parse guard that the Resume of this file proposed for rename was NOT added: a name that passes the identifier check but still breaks a file is not caught. Go, Kotlin and other languages are not checked except for the empty name.'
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

Fixed by `7eab3a15d` for the invalid-name part. The parse guard after a rename was not added. See Fix.

## Fix

`do_rename` (`src/tools/symbol/edit_code.rs`) calls `validate_rename_target(new_name, lang)` before the language server is asked. It refuses an empty name for every language. For python, rust, go, java, javascript and typescript it checks the identifier grammar (letters, digits, underscore; `$` for java, javascript and typescript; a `r#` prefix for rust). For python it also refuses the reserved words (`PYTHON_KEYWORDS`). A Rust keyword stays allowed because rust-analyzer writes it as a raw identifier.

## Fix provenance

- **SHA:** `7eab3a15d` (`experiments`)
- **patch-id:** `f9c0fb70b38f234191e492a3555791fbb996d24c`

The same commit fixes eight other findings of Albert's batch.

## Tests added

Four tests in `src/tools/symbol/tests.rs`: `a_python_rename_target_must_be_a_non_keyword_identifier`, `a_rust_rename_target_keeps_keywords_but_refuses_non_identifiers`, `a_dollar_prefixed_name_is_valid_for_the_languages_that_allow_it` and `an_unchecked_language_refuses_only_the_empty_name`. All four failed against the stub (measured 2026-11-17).

## Verified live

2026-11-17 on server build `60382d8d6`, Python fixture: `new_name="class"` answers `new_name 'class' is a python keyword and cannot name a symbol` and `new_name="1x"` answers `is not a valid python identifier`, both with `Nothing was written.` The fixture stayed clean (`git status`). So the call in `do_rename` is wired. The empty name and the Rust and JavaScript cases were not run live.

## References

- Ledger entry `2026-11-17-edit-code-rename-writes-any-target-name-and-a-python-file` in `docs/trackers/ledgers/albert-feedback/`.
