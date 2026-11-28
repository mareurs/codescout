---
kind: entry
status: done-archived
title: 'BL-28: a directory named `--help` sits untracked in the repo root'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-28
**Task:** a directory literally named `--help` sits untracked in the repo root, containing an initialised codescout project (.codescout/index-state.json)
**Status:** done-archived
**Phase:** 3
**Bug:** [[2026-08-16-stray-help-directory-with-a-codescout-project-in-the-repo-root]]
**Next:** Done, archived — mechanism FOUND. src/bin/sync_project.rs (a SEPARATE binary from the main CLI) took args.next() as the project root with no validation, so `sync-project --help` set root="--help" and record_index_state:true wrote .codescout/index-state.json into it. The filing recorded hypothesis 1 as 'rejected' after testing four MAIN-binary invocations — it was correct all along and the probe was scoped wrong ([[reconnaissance-patterns-archived-entries:R-86]] again; second time this repo under-counted sync_project's entry points). Fixed with parse_args refusing any leading dash, plus two adjacent panics (no-args expect, file_name().unwrap() on '.'). Mutation-verified, then reproduced end-to-end against the built binary: nothing created. Gate: 3979 tests.

### BL-28 — a directory named `--help` sits untracked in the repo root
**done**
