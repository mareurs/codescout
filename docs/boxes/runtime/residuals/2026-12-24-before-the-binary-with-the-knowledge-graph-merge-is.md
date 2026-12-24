---
kind: entry
status: open
title: 'Before the binary with the knowledge graph merge is installed: time box decisions, find, show and check on a release build against 99589bf36'
created: 2026-12-24
entry_kind: residual
log:
- '2026-12-24 open created codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
status_since: 2026-12-24
---

**Why:** the merge 1a9bbd303 is on `experiments`; the installed binary (`99589bf36`) is older. In usage.db of 2026-12-24, box calls from the branch's worktree with the branch's build took 20 to 141 s (`show` 141 s, `check --garden` 96 s, `find` 77 and 93 s, `decisions --judged` 53 to 66 s).

**Not proof of a regression:** the one branch build I timed myself was a 488 MB debug build. `box decisions` took 55 s on it (second run) and 1.3 s on the installed release binary, in the same worktree. The profile of the build behind the usage.db rows is not known.

**Do:** build release, run each verb twice in the main checkout with both binaries, compare the second runs. Replay then too the bug 2026-12-24-mcp-tool-call-content-fails-to-match-anchored-box-entries, whose fix 3661a76ef is also not in the installed binary.
