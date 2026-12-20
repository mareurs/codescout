---
kind: entry
status: fixing
title: 'box scratch has no edit verb: an agent that wants to update its plan or todo entry tries scratch edit and is refused (10 of 19 scratch verb refusals in 7 days of one repository, in 13 sessions; also now, find and get)'
created: 2026-12-19
entry_kind: friction
friction_kind: other
log:
- '2026-12-19 inbox created codescout:057726c4-5f3a-4fa1-bfe0-2f9e242043a7'
- '2026-12-20 inbox -> fixing codescout:agy:e5956d9d-04cb-4468-ab12-6c7c5ea3b5a2'
session: 057726c4-5f3a-4fa1-bfe0-2f9e242043a7
severity: low
status_since: 2026-12-20
tool: box
---

No detail given.

## Now

Fixed on `experiments` in commits `92a13d531` and `d87cada1b`: added `scratch edit <entry> [--old T --new T]... [--title T] [--text body|old|new -]` to `src/cli/boxes/scratch.rs` with unit tests. Pending targeted Rust test run, clippy, and rebuild verification.
