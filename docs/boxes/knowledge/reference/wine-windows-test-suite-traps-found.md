---
kind: entry
status: in-force
title: 'Wine Windows test suite: Traps found'
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
revisit_by: 2027-03-14
status_since: 2026-12-13
---

- Node `process.stdout` on a pipe made by a LINUX process fails with `open EBADF` under Wine. A file works, and so do
  pipes made by a Wine process (the pyright language server answers `initialize` in 0.3 s from a Wine Python). So
  redirect Node's output to a file, and drive codescout over HTTP, not stdio.
- A symbol in a module whose name is a standard-library name gives a false "partial" result: `from textwrap import
  dedent` resolves to the typeshed stub, so pyright reports 3 references for `textwrap.dedent` on Linux and under Wine,
  however long it runs. Not a warm-up effect. Use `pkg.build_chain`.
- `rm -rf` is blocked by the run_command guard; use fresh directory names instead.
- `git add -- <directory>` makes the stage log record the new files with owner `-` and route `unnamed`, and the
  pathspec-commit guard then refuses them as another session's. Fix, with no ack: `git reset -q -- <files>` (index
  only), then `git add -- <file> <file> ...` naming each file; the log then records your session id with route
  `named`. Only for files you wrote yourself.
- Another session may archive a bug file while you edit it: `doc(move)` carries the working-tree content, so your
  edits land in THEIR commit and the id changes (5d2b664a26dfaee3 became 659e1b6e59f10840). Look the file up by path
  before you try to commit it.

**Part of:** [[wine-windows-test-suite-set-up-2026-11-08]]
