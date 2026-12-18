---
kind: entry
status: blocked
title: doc(move) lists only some citing files, and it does not touch memory anchors
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:166477e8-bb8f-48f9-9305-fb2060dc9977'
- '2026-12-17 open -> blocked codescout:post-release-d16'
- '2026-12-18 edited:revisit_by codescout:53442150-b8fe-42da-8e11-5db8672645c2'
- '2026-12-18 edited:revisit_when codescout:53442150-b8fe-42da-8e11-5db8672645c2'
revisit_when: the operator decides whether doc(move) repoints or names .anchors.toml files and non-md citers
status_since: 2026-12-17
---

**What happened:** after `doc(move)` of `architecture-boundary-measurement.md`, `git grep` still found two citing lines in `docs/trackers/architecture-boundary-session-log.md` (a relative link and a path). That file was not in `inbound_path_citations`. A repo-wide search by file name, run for the 9 moves, found 3 more citing files that the responses had not listed: `docs/trackers/observer-blindness.md` (for `run-command-pipeline`), `docs/research/2026-11-11-usage-stats-latency.md` and one open issue (for `friction-deep-dive-2026-10`).

**Also:** a research memory anchors a tracker by path in `.codescout/memories/research/rust-toolchain-upgrade-20261105.anchors.toml` (`path = "docs/trackers/rust-toolchain-upgrade.md"`, with a content hash). The move did not touch it, and neither the move response nor the pre-commit hook named it. I found it by chance with `grep` in `.codescout/memories`.

**Also:** a tracker without an `id:` line (`architecture-boundary-measurement`) moves by its key, and the new id appears only in the catalog. The skill and the move help do not say this.

**Cost:** a safety net in my helper (`git grep -F <file name>` over the tracked files, then repoint) and a manual memory check per move.

**Wanted:** the move lists every tracked file that names the old path or file name, plus every memory anchor, or it repoints them. The pre-commit hook "warn when a moved path is still cited" is the right place for the list, but it passed with citations left.

## Now

Narrowed 2026-12-17: the missing-citer part is not reproduced (`files_mentioning` in `src/librarian/tools/mv.rs` scans every file and caps the list at 20, with a full count). Still open: `doc(move)` neither repoints nor names `.anchors.toml` files, the pre-commit hook scans only `*.md`, and a tracker with no `id:` moves by its key, which no text says. Waits on the operator: whether the move should do any of it.
