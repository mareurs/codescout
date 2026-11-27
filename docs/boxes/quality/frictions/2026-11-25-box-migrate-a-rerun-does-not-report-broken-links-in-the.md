---
kind: entry
status: fixed-verified
title: 'box migrate: a rerun does not report broken links in the files it already moved'
closed: 2026-11-27
created: 2026-11-25
entry_kind: friction
friction_kind: other
log:
- '2026-11-25 inbox created codescout:e92f6828-30de-424b-8042-683a37e13e68'
- '2026-11-27 inbox -> fixed-verified codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
session: e92f6828-30de-424b-8042-683a37e13e68
severity: low
status_since: 2026-11-27
tool: codescout box migrate
---

A rerun of box migrate folds late entries and rewrites old collection keys, but it names no link that stays broken in a file moved by an earlier run. The operator finds them only by reading the moved files or by running box check.

## Closed

Fixed in part by 32c3874a0 and pinned by 524e8b233. A rerun now rewrites a relative link in a file an earlier run moved, when its target is a path some run moved (the pair is known): test a_rerun_rewrites_a_relative_link_in_a_file_an_earlier_run_moved passed without a code change, as the rewrite of 32c3874a0 covers it, and a mutant that skips files that stay is killed by three tests. Not done: a link whose target never existed (a dead link) is still not reported by migrate, which sees only the text files; box check reports those. Closed because the links that the move itself breaks are no longer left to find by reading.
