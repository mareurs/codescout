---
kind: entry
status: fixing
title: 'box scratch has no edit verb: an agent that wants to update its plan or todo entry tries scratch edit and is refused (10 of 19 scratch verb refusals in 7 days of one repository, in 13 sessions; also now, find and get)'
created: 2026-12-19
entry_kind: friction
friction_kind: other
log:
- '2026-12-19 inbox created codescout:057726c4-5f3a-4fa1-bfe0-2f9e242043a7'
- '2026-12-20 inbox -> fixing fix/triage-wave-a-b (ec6666d8a)'
session: 057726c4-5f3a-4fa1-bfe0-2f9e242043a7
severity: low
status_since: 2026-12-20
tool: box
---

No detail given.

## Now

Fixed on branch `fix/triage-wave-a-b` in commit `ec6666d8a`: added `scratch edit <entry> [--old T --new T]... [--title T] [--text body|old|new -]` to `src/cli/boxes/scratch.rs` with unit tests. Pending Rust test run (disk slots currently full) and merge/rebuild verification.
