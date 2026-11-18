# A-013 — `create_file` with a path ending in `/` creates a regular file and echoes the slash

- **Kind:** bug
- **Severity:** low
- **Surface:** `create_file`
- **Date:** 2026-11-17
- **Build:** afac1bb72

**Did:** `create_file(path="tests/fixtures/python-library/trail/", content="x")`, then `ls -ld tests/fixtures/python-library/trail tests/fixtures/python-library/trail/`. Removed afterwards.

**Expected:** a refusal ("a trailing slash names a directory; give a file name"), or a created directory.

**Got:**

```
{"status":"ok","rel_path":"tests/fixtures/python-library/trail/"}

-rw-rw-r-- 1 … 1 … tests/fixtures/python-library/trail
ls: cannot access 'tests/fixtures/python-library/trail/': Not a directory
```

A one-byte regular file named `trail` exists; the reply names `trail/`.

**Repro:** 1/1, measured 2026-11-17 (a subagent saw the same).

**Measured:** 2026-11-17: the call and the `ls`.

**Root cause:** not investigated.

**Evidence:** quoted above.

**Cost:** a misleading success; the agent believes it created a directory and later fails on `Not a directory`.

**Known?** No.

**Idea:** reject paths ending in a separator in `create_file`.
