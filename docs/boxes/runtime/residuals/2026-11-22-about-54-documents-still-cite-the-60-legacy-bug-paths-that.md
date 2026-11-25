---
kind: entry
status: done
title: About 54 documents still cite the 60 legacy bug paths that moved into the bugs box
closed: 2026-11-22
created: 2026-11-22
entry_kind: residual
log:
- '2026-11-22 open created codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
- '2026-11-22 open -> done codescout:5443bcbc-7b96-44df-a06c-1956269648bb'
status_since: 2026-11-22
---

The 60 citations that the commit hook counted in 54 documents are repointed in commit `7a8154891`. The commit message says "97 by the repoint verb, 25 by hand"; the measured split is 83 citations through the door and 38 by hand.

The 52 citations in 30 files outside `docs/` (source comments and strings, tests, two scripts, six memories and two anchors files) are repointed in commit `e35f2f4b9`, by `scripts/repoint_files.py`. `cargo test --lib prompts` passes (162). The full gate was not run: the shared checkout holds other sessions' uncommitted files.

**Left by design:** the backups in `.codescout/memories/.history/` (untracked), the audit log, and the fixtures of the repoint tests.

**For the operator:** the anchors of `albert-feedback-state` and `tracker-lifecycle-parked-items` keep the old hash of the moved file, so they report it as changed. `memory(action="reviewed")` re-hashes every anchor of a topic and answers ok without naming the ones that had changed (bug in the bugs box), so run it only after reading the topic.
