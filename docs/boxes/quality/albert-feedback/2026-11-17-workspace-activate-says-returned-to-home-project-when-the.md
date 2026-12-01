---
kind: entry
status: fixed
title: workspace(activate) says "Returned to home project" when the project was already home
build: afac1bb72
closed: 2026-11-17
created: 2026-11-17
entry_kind: friction
log:
- '2026-11-17 open created codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-17 open -> known codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
- '2026-11-17 known -> fixed codescout:820e18c8-f707-471c-86cf-6c9fcf7aee22'
severity: low
status_since: 2026-11-17
surface: workspace(activate) hint text
---

Source: Albert's batch `albert-feedback-2026-11-part2`, finding A-102, reported 2026-11-16.

**Did:** In a session where the private project was already the home and active project (no foreign activation had happened), called `workspace(action="activate", path="<project>")`. Repeated once later in the same session.

**Expected:** A hint that matches what happened, for example "Already the active home project; re-activated", or no hint.

**Got:** `"hint": "Returned to home project. CWD: <project>. Run workspace(action='status') to check memory staleness."` both times. "Returned" implies that the server had been pointed at another project, which it had not.

**Repro:** 2/2. Fresh session, home project active, call activate on the same path.

**Evidence:** None kept.

**Re-check 2026-11-17 (server build `325a43f86`):** reproduces. The first activation of the session, with no other project active, answered "Returned to home project". Filed as `docs/issues/archive/2026-11-17-workspace-activate-says-returned-to-home-project-when-the-project-was-already-home.md`.

**Fixed:** 2026-11-17 at `7eab3a15d` (patch-id `f9c0fb70b38f`). `activate` says `Already the active home project; nothing changed` when the root did not change. Issue: `docs/issues/archive/2026-11-17-workspace-activate-says-returned-to-home-project-when-the-project-was-already-home.md`.

**Verified live:** 2026-11-17 on server build `60382d8d6`: re-activating the active home project answers `Already the active home project; nothing changed.`

**Cost:** Small. The agent has to reason about whether some other caller moved the active project (the workspace-state guide warns about that race), and may run an extra status call.

**Known?** No open issue found in a quick search.

**Idea:** Distinguish "re-activated (already home)" from "returned to home from <other project>".
