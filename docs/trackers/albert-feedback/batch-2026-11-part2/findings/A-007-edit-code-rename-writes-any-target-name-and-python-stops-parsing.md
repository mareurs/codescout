# A-007 — `edit_code(action="rename")` writes any target name; for Python the file stops parsing and the symbol can no longer be found

- **Kind:** bug
- **Severity:** high for Python (a syntax error written under `status: ok`); no defect observed for Rust
- **Surface:** `edit_code` (action `rename`)
- **Date:** 2026-11-17
- **Build:** afac1bb72

**Did:** on the Python fixture `tests/fixtures/python-library` (function `duty_multiplier` in `library/pricing/duties.py`, re-exported in `library/pricing/__init__.py` as `apply_duty`), language server warm, each case followed by `git checkout -- tests/fixtures/python-library`:

1. `edit_code(action="rename", symbol="duty_multiplier", path="library/pricing/duties.py", new_name="class", workspace=<fixture root>)`
2. the same with `new_name="1x"`
3. the same with `new_name=""`
4. after case 1, rename back: `edit_code(action="rename", symbol="class", …, new_name="duty_multiplier")`

Rust control, fixture `tests/fixtures/edit-eval-rust`: `new_name="fn"`.

**Expected:** the target is checked as an identifier for the file's language before anything is written, or the same parse guard that `replace` already applies runs after the rename and restores the file.

**Got:**

```
1: ok, files_changed 2. Disk: "def class() -> float:" and
   "from library.pricing.duties import class as apply_duty".
   python3 ast.parse: SyntaxError: invalid syntax  (line 4, "def class() -> float:")
2: ok, files_changed 2.
3: ok, files_changed 2. Disk: "def () -> float:" and
   "from library.pricing.duties import  as apply_duty".
4: {"ok": false, "error": "symbol not found: class",
    "hint": "Use symbols(path) to list symbols. Trait impl methods use format 'impl Trait for Struct/method'."}
Rust: ok; disk has "pub fn r#fn()" (rust-analyzer escapes the keyword) — valid code.
```

After case 1 the file no longer parses, so the symbol cannot be addressed by name again; recovery needs `edit_file` or `git checkout`. The hint on case 4 is a Rust hint on a Python call.

**Repro:** 3/3 for cases 1–3, measured 2026-11-17.

**Measured:** 2026-11-17: each call, then `grep` of the two files and `python3 -c "import ast; ast.parse(open(...).read())"` for case 1.

**Root cause:** not investigated. The Rust result shows the validation, where it exists, belongs to the language server.

**Evidence:** quoted above.

**Cost:** a silent break across two files that is found only at import or test time, plus a lookup trap afterwards.

**Known?** No. Related, different symptom: `docs/issues/archive/2026-08-08-edit-code-rename-under-reaches-and-reports-ok.md` (rename left call sites behind; fixed).

**Idea:** reject empty names and names that are keywords or invalid identifiers for the language (the grammar is small per language); then run the existing post-edit parse guard on every file the rename touched and restore on failure.
