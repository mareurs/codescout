---
kind: entry
status: fixed
title: create_file with a path ending in a slash creates a regular file and echoes the slash
build: afac1bb72
closed: 2026-11-17
created: 2026-11-17
entry_kind: bug
log:
- '2026-11-17 open created codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-17 open -> known codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-17 known -> fixed codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
severity: low
status_since: 2026-11-17
surface: create_file
---

Source: Albert's batch `albert-feedback-2026-11-part2`, finding A-013, reported 2026-11-17.

**Did:** `create_file(path="tests/fixtures/python-library/trail/", content="x")`, then `ls -ld tests/fixtures/python-library/trail tests/fixtures/python-library/trail/`. Removed afterwards.

**Expected:** A refusal ("a trailing slash names a directory; give a file name"), or a created directory.

**Got:**

```
{"status":"ok","rel_path":"tests/fixtures/python-library/trail/"}

-rw-rw-r-- 1 … 1 … tests/fixtures/python-library/trail
ls: cannot access 'tests/fixtures/python-library/trail/': Not a directory
```

A one-byte regular file named `trail` exists. The reply names `trail/`.

**Repro:** 1/1 (a subagent saw the same).

**Re-check 2026-11-17 (server build `325a43f86`):** reproduces. A one-byte regular file `trail` was created and the reply named `trail/`. Filed as `docs/issues/archive/2026-11-17-create-file-with-a-path-ending-in-a-slash-creates-a-regular-file.md`.

**Fixed:** 2026-11-17 at `7eab3a15d` (patch-id `f9c0fb70b38f`). `create_file` refuses a path with a trailing slash and writes nothing. Issue: `docs/issues/archive/2026-11-17-create-file-with-a-path-ending-in-a-slash-creates-a-regular-file.md`.

**Verified live:** 2026-11-17 on server build `60382d8d6`: the call is refused (`has a trailing slash, which names a directory`) and nothing is written.

**Cost:** A misleading success. The agent believes it created a directory and later fails on `Not a directory`.

**Known?** No.

**Idea:** Reject paths that end in a separator in `create_file`.
