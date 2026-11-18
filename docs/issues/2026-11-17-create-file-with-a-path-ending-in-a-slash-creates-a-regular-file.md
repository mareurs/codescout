---
id: '62ded99d184d194c'
kind: bug
status: fixed
title: 'BUG: create_file with a path ending in a slash creates a regular file and echoes the slash'
owners:
- marius
tags:
- cluster/unclassified
- albert-feedback
- create_file
closed: 2026-11-17
opened: 2026-11-17
severity: low
---

# BUG: create_file with a path ending in a slash creates a regular file and echoes the slash

## Summary

`create_file(path="…/trail/", content="x")` creates a one-byte regular file named `trail` and answers `ok` with `rel_path` set to `…/trail/`. The reply names a directory; the disk holds a file. Reported by Albert (finding A-013, batch `albert-feedback-2026-11-part2`).

## Class fit

No reserved class fits: a path syntax that means "directory" is not checked by the write tool, and the success reply repeats the caller's spelling. `cluster/unclassified` keeps that uncertainty, because no other record in the roster shares this mechanism.

## Symptom (Effect)

```
create_file(path="tests/fixtures/python-library/trail/", content="x")
-> {"status":"ok","rel_path":"tests/fixtures/python-library/trail/"}

ls -ld tests/fixtures/python-library/trail
-> -rw-r--r-- 1 … 1 … tests/fixtures/python-library/trail
```

## Reproduction

1/1 on build `325a43f86` (2026-11-17); the file was removed afterwards. Albert: 1/1 on `afac1bb72`; a subagent saw the same.

## Environment

Linux, Claude Code, server build `325a43f86` (8 commits behind HEAD `331d23d45`).

## Root cause

Not investigated.

## Evidence

- The call and the `ls`, 2026-11-17.

## Hypotheses tried

None.

## Workarounds

Pass a file name, never a trailing slash.

## Resume

Fixed by `7eab3a15d`. See Fix.

## Fix

`create_file` (`src/tools/create_file.rs`) refuses a `path` that ends in `/` or `\`, before it resolves or writes anything: `path '…' has a trailing slash, which names a directory`, with a hint to give a file name (missing parent directories are created).

## Fix provenance

- **SHA:** `7eab3a15d` (`experiments`)
- **patch-id:** `f9c0fb70b38f234191e492a3555791fbb996d24c`

The same commit fixes eight other findings of Albert's batch.

## Tests added

`a_path_ending_in_a_separator_is_refused_and_nothing_is_written` in `src/tools/create_file.rs`. It failed against the old code (measured 2026-11-17) and also asserts that nothing was created.

## Verified live

2026-11-17 on server build `60382d8d6`: `create_file(path="tests/fixtures/python-library/trail/")` answers `path '…/trail/' has a trailing slash, which names a directory` and writes nothing.

## References

- Ledger entry `2026-11-17-create-file-with-a-path-ending-in-a-slash-creates-a-regular` in `docs/trackers/ledgers/albert-feedback/`.
