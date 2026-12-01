---
kind: entry
status: fixed
title: edit_code rename writes any target name, and a Python file stops parsing
build: afac1bb72
closed: 2026-11-17
created: 2026-11-17
entry_kind: bug
log:
- '2026-11-17 open created codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-17 open -> known codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-17 known -> fixed codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
severity: high
status_since: 2026-11-17
surface: edit_code action rename
---

Source: Albert's batch `albert-feedback-2026-11-part2`, finding A-007, reported 2026-11-17. Severity is high for Python (a syntax error written under `status: ok`); no defect was observed for Rust.

**Did:** On the Python fixture `tests/fixtures/python-library` (function `duty_multiplier` in `library/pricing/duties.py`, re-exported in `library/pricing/__init__.py` as `apply_duty`), language server warm, each case followed by `git checkout -- tests/fixtures/python-library`:

1. `edit_code(action="rename", symbol="duty_multiplier", path="library/pricing/duties.py", new_name="class", workspace=<fixture root>)`
2. The same with `new_name="1x"`.
3. The same with `new_name=""`.
4. After case 1, rename back: `edit_code(action="rename", symbol="class", …, new_name="duty_multiplier")`.

Rust control, fixture `tests/fixtures/edit-eval-rust`: `new_name="fn"`.

**Expected:** The target is checked as an identifier for the file's language before anything is written. Or the parse guard that `replace` already applies runs after the rename and restores the file.

**Got:**

```
1: ok, files_changed 2. Disk: "def class() -> float:" and
   "from library.pricing.duties import class as apply_duty".
   python3 ast.parse: SyntaxError: invalid syntax  (line 4)
2: ok, files_changed 2.
3: ok, files_changed 2. Disk: "def () -> float:" and
   "from library.pricing.duties import  as apply_duty".
4: {"ok": false, "error": "symbol not found: class",
    "hint": "Use symbols(path) to list symbols. Trait impl methods use format 'impl Trait for Struct/method'."}
Rust: ok; disk has "pub fn r#fn()" (rust-analyzer escapes the keyword), which is valid code.
```

After case 1 the file no longer parses, so the symbol cannot be addressed by name. Recovery needs `edit_file` or `git checkout`. The hint on case 4 is a Rust hint on a Python call.

**Repro:** 3/3 for cases 1 to 3.

**Root cause:** Not investigated. The Rust result suggests that the validation, where it exists, belongs to the language server.

**Re-check 2026-11-17 (server build `325a43f86`):** reproduces for `new_name="class"`: the file holds `def class() -> float:` and `ast.parse` raises `SyntaxError`. In that run the language server resolved no reference outside the declaration file, so the reply was `status: incomplete` with a `completeness_warning`, not `ok`; the invalid name was still written and not flagged. The cases `1x`, the empty name and the rename back were not re-run. Filed as `docs/issues/archive/2026-11-17-edit-code-rename-writes-any-target-name-and-a-python-file-stops-parsing.md`.

**Fixed:** 2026-11-17 at `7eab3a15d` (patch-id `f9c0fb70b38f`), for the invalid name: `rename` refuses an empty name for every language and a non-identifier or Python keyword for python, rust, go, java, javascript and typescript. NOT added: the post-edit parse guard on the files a rename touched. Issue: `docs/issues/archive/2026-11-17-edit-code-rename-writes-any-target-name-and-a-python-file-stops-parsing.md`. The validator is unit-tested; its call in `do_rename` was read, not run.

**Verified live:** 2026-11-17 on server build `60382d8d6`, Python fixture: `new_name="class"` and `new_name="1x"` are refused and nothing is written. This supersedes "read, not run" above.

**Cost:** A silent break across two files, found only at import or test time, plus a lookup trap afterwards.

**Known?** No. Related, different symptoms: `docs/issues/archive/2026-08-08-edit-code-rename-under-reaches-and-reports-ok.md` (fixed); `docs/issues/archive/2026-11-12-lsp-rename-answering-null-becomes-an-opaque-decode-error.md` (fixed); `docs/issues/archive/2026-11-11-edit-code-rename-writes-a-stale-lsp-range-into-the-wrong-bytes-and-reports-ok.md` (fixed). Not re-checked against the current build.

**Idea:** Reject empty names and names that are keywords or invalid identifiers for the language. Then run the existing post-edit parse guard on every file the rename touched and restore on failure.
