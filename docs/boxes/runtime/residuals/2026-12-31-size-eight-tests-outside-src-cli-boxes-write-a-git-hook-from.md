---
kind: entry
status: open
title: 'size: eight tests outside src/cli/boxes write a git hook from the test process and can meet Text file busy'
created: 2026-12-31
direction: box
entry_kind: residual
log:
- '2026-12-31 open created codescout:f3937d7f-09f6-4533-9e67-dbfd510252e2'
source: session f3937d7f, helper promote-anchor-forwarding
status_since: 2026-12-31
---

A test that writes a git hook itself can fail now and then. Another test's fork can hold that file open for writing, and git then cannot exec the hook: `fatal: cannot exec '.git/hooks/pre-commit': Text file busy`. Measured 2026-12-31 with a hook held open: `git commit` exits 1 with that text in place of the hook's own, and `git add` exits 0 without its hook.

The unit tests of `src/cli/boxes` use the helper `git_hook` (src/cli/boxes/mod.rs, a9002b90d), which writes the hook from a child process. These places still write it directly; no failure was seen in them:
- tests/cli_box.rs: four, each `let hook = fx.root.join(".git/…/pre-commit")`
- tests/cli_box_scratch.rs: two
- tests/cli_py.rs: one
- src/tools/run_command/tests.rs: one

`cargo nextest` runs each test in its own process, so this needs `cargo test`.

Next: a copy of `git_hook` that the integration tests can share (they cannot call the one of the crate's unit tests), and these eight calls moved to it. Close this as `wontfix` if no such failure is seen.
