# A-005 — `tree` answers "(empty directory)" for a path that does not exist, for a file, and for `max_depth=0` / `limit=0`

- **Kind:** bug
- **Severity:** high (a wrong result shown as right)
- **Surface:** `tree`
- **Date:** 2026-11-17
- **Build:** afac1bb72

**Did:** four calls in the codescout repository, home project active, nothing else running:

1. `tree(path="src/this/does/not/exist")`
2. `tree(path="src/main.rs")` (a file)
3. `tree(path="src", max_depth=0)`
4. `tree(path="src", limit=0)`

Control in the same state: `tree(path="src", depth=1)` lists 38 entries.

**Expected:** for a missing path, an error that names the nearest existing directory, as `symbols` and `read_file` do (`path not found: …  Nearest existing directory: …`). For a file, either the file's own line or an error that says it is a file. For `max_depth=0` and `limit=0`, a refusal or an explicit statement of what was returned and why.

**Got:** the same single line for all four:

```
(empty directory)
```

**Repro:** 4/4, measured 2026-11-17 on a clean tree. Needs no setup.

**Measured:** 2026-11-17: the four calls above, results read. Control call listed the real entries.

**Root cause:** not investigated.

**Evidence:** quoted above; no transcript attached.

**Cost:** an agent that mistypes a directory name, or passes a file path, concludes the directory is empty and carries on with a false premise. Nothing in the answer hints at a typo. Rated high because it is a wrong answer in the same shape as a right one.

**Known?** No. Searched `docs/issues/` (including `archive/`) and `docs/trackers/frictions/` for "empty directory"; the hits are unrelated (test fixtures, a doc-create leftover directory).

**Idea:** missing path → `RecoverableError` with the nearest existing directory; file path → say so; zero `max_depth`/`limit` → refuse like other tools do for out-of-range values, or print `0 entries shown of N`.
