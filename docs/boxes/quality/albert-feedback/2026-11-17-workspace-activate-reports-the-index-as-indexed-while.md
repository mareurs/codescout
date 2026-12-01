---
kind: entry
status: known
title: workspace(activate) reports the index as "indexed" while workspace(status) says it is behind
build: afac1bb72
closed: 2026-11-17
created: 2026-11-17
entry_kind: friction
log:
- '2026-11-17 open created codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-17 open -> known codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
severity: low
status_since: 2026-11-17
surface: workspace(activate) against workspace(status)
---

Source: Albert's batch `albert-feedback-2026-11-part2`, finding A-101, reported 2026-11-16.

**Did:** In a private project, called `workspace(action="status")`, then (same session, minutes later, no index build in between) `workspace(action="activate", path="<project>")` on the same project.

**Expected:** Both responses describe the index the same way, or activate at least carries the "behind HEAD" state that status reports.

**Got:** `status` returned `index.status: "behind"`, `behind_commits: 6`, `last_indexed_commit` against `head_commit`, and the hint "Index is behind HEAD; run index(action='build') to catch up." The activate response returned only `"index": {"status": "indexed"}`, and its Project Status block said "Semantic index: Built". An agent that reads only the activate response believes the index is current.

**Repro:** 1/1. Any project whose index is a few commits behind HEAD: run status, then activate, compare the `index` fields.

**Evidence:** None kept.

**Re-check 2026-11-17 (server build `325a43f86`):** reproduces. The session-start notice said the index was 1 commit behind HEAD; the first `workspace(activate)` answered `"index": {"status": "indexed"}`; a later `workspace(status)` answered `behind`, `behind_commits: 1`. Caveat: the two calls were minutes apart and no status call was made at activate time. Filed as `docs/issues/archive/2026-11-17-workspace-activate-reports-the-index-as-indexed-while-status-says-it-is-behind.md`.

**Cost:** None here (status had been read first). Risk: a stale index is trusted after activation.

**Known?** Related, not the same: `docs/issues/archive/2026-11-04-semantic-bootstrap-disagrees-with-queryable-index.md` (a bootstrap that says "not built" while the index is queryable). Albert found no open issue for activate hiding "behind".

**Idea:** Reuse the status payload's index fields (`status`, `behind_commits`) in the activate response, or say "indexed (6 commits behind HEAD)".
