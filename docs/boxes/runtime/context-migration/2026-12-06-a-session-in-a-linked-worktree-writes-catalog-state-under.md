---
kind: entry
status: promoted
title: a session in a linked worktree writes catalog state under the worktree path, so the main checkout's export never sees it
closed: 2026-12-06
created: 2026-12-06
entry_kind: lesson
log:
- '2026-12-06 open created codescout:3b34d05e-1eab-45a3-8e7b-ff91ac1b4237'
- '2026-12-06 open -> promoted codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-12-06
---

**What happened:** In the O2 run the main export of report-poc missed 15 notes on `evidence-agent-session-log.md`: the catalog row held only the Codex worktree path (`~/.codex/worktrees/e511/...`), because the session that wrote them worked there. The same held for a production-promotion note of ie-pal-engine (worktree `b5be`). Both were found only by a later audit of the five worktrees and recovered by hand (`report-poc:d8177b2a`, `ie-pal-engine:6fb58a7`).

**Lesson:** Before a repository's export, list its worktrees (`git worktree list`, Codex ones included) and count the catalog-only rows under each worktree path; the census must group rows by worktree, not only by git root. Recover what is worth keeping into the main checkout's files before the old catalog goes, and do not remove a worktree that holds unmerged commits without its owner.

## Closed

**Promoted to:** [[a-per-checkout-migration-does-not-see-the-work-in-the]]
