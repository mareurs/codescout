---
id: f89eb3eb478a4f1f
kind: bug
status: open
title: A memory topic that the memory tool creates is mode 0600, while its anchor sidecar from the same write is 0644
owners:
- marius
tags:
- cluster/unclassified
closed: null
opened: 2026-11-20
related: []
severity: low
unverified: 'Not checked: macOS; Windows has no Unix mode; whether any reader of the memory directory runs as another user.'
---

# BUG: A memory topic that the memory tool creates is mode 0600, while its anchor sidecar from the same write is 0644

## Summary

`memory(action="write")` on a new topic leaves the topic file `0600` and its `.anchors.toml` sidecar `0644`. The cause is the staging file of `WriteTransaction::write`: `tempfile::NamedTempFile` creates it `0600`, and the code copies a mode only when the topic already exists. So a topic keeps `0600` on every later memory write, until another writer replaces the file: a git checkout or merge that rewrites it gives `0644` (`box-pattern-state.md` was rewritten by git at 2026-11-20 14:31 and is `644`). Git stores `100644`, so a clone is not affected; the effect is local to the checkout.

## Class fit

No reserved class fits, so this carries `cluster/unclassified`. The defect is one write path that takes its final file mode from a library default, while the other writer of the same store (`util::fs::atomic_write`, used for the sidecar) takes `0666 & !umask`. It differs from a doc-contradicted-by-code case because no document claims a mode for a topic file; only the history files are documented as `0600`.

## Symptom (Effect)

Measured 2026-11-20 at `7dd906bb3`, umask `0022`, one `memory(action="write", topic="zz-smoke-20261120")` and one `add`:

```
-rw-r--r-- 1 marius marius 370 16:29:04 .codescout/memories/zz-smoke-20261120.anchors.toml
-rw------- 1 marius marius 274 16:29:04 .codescout/memories/zz-smoke-20261120.md
```

In the main checkout, 14 of the 33 top-level topic files are `600` (subdirectories such as `research/` not counted; `research/python-script-runner-state-20261117.md` is also `600`) (`stat -c %a .codescout/memories/*.md`), 18 are `644`, 1 is `664`. The oldest `600` file by mtime is `bug-triage-2026-10-27.md` (2026-10-30). The test topic was deleted afterwards.

## Reproduction

1. With umask `0022`, call `memory(action="write", topic="<new topic>", content="# t\n\n## A\n\nx `src/lib.rs`\n")`.
2. `stat -c '%a %n' .codescout/memories/<new topic>.md .codescout/memories/<new topic>.anchors.toml` gives `600` and `644`.
3. Later `edit`, `add` or `drop` calls keep `600`.

## Environment

Linux x86_64, codescout 0.15.0 release binary built 2026-11-20 16:23, MCP over stdio from Claude Code, branch `experiments` at `7dd906bb3`.

## Root cause

`src/memory/write_transaction.rs`, `WriteTransaction::write`: `tempfile::NamedTempFile::new_in(parent)` creates the staging file with mode `0600` (the tempfile crate's default). The next line copies `symlink_metadata(&self.path)` permissions only when the target exists. For a new topic nothing is copied, and `persist` renames the `0600` file into place. On every later write the existing `0600` is copied forward. Inferred from the code and measured once by the reproduction above (2026-11-20). The staging code was introduced by `a6ec001c3` (2026-10-14), found with `git log -S'NamedTempFile::new_in(parent)'`.

By contrast, `src/util/fs.rs` `create_staging_file` creates a new target with the default `0666 & !umask` and makes the staging file private only when the target exists. The sidecar goes through it (`src/memory/anchors.rs`, `write_anchor_file`).

## Evidence

See Symptom. `git ls-files -s` shows `100644` for `artifact-identity-state.md` and `lsp-worktree-routing-state-20261118.md`, which are `600` on disk.

## Hypotheses tried

1. **Hypothesis:** the `0600` comes from the history backup code (`.history/` files are `0600` by design). **Test:** read `WriteTransaction::write`. **Verdict:** rejected; the backup sets `0600` on its own file only, and the topic file is a separate `NamedTempFile`.
2. **Hypothesis:** this is the setuid bug of `docs/issues/archive/2026-10-17-atomic-write-replace-keeps-setuid-and-takes-the-pointed-at-files-mode.md`. **Verdict:** rejected; that bug is about replacing an existing file through `atomic_write`, and memory topics do not use `atomic_write`.

## Fix

Not started. A likely fix: when the target does not exist, set the staging file's mode to `0o666 & !umask` before `persist`, or create the staging file through `util::fs` so both writers share one rule. A test should assert that a new topic and its sidecar get the same mode under a fixed umask. Whether existing `0600` topics are repaired is the operator's call.

## Tests added

None yet.

## Workarounds

`chmod 644 .codescout/memories/*.md`. A local reader that runs as another user cannot read a `0600` topic until then.

## Resume

Write a failing test in `src/memory/write_transaction.rs` tests: set umask `0o022` (or compare with a file that `std::fs::write` creates in the same directory), write a new topic through `MemoryStore`, and assert the topic file's mode equals that comparison mode. Then change `WriteTransaction::write`.

## References

- `src/memory/write_transaction.rs` (`WriteTransaction::write`)
- `src/util/fs.rs` (`create_staging_file`, `atomic_write_with`)
- `docs/conventions/memory-write-history.md` (history files `0600`, directories `0700`)
