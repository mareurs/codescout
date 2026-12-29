---
kind: entry
status: inbox
title: 'Every workspace activate repeats operator chores and the custom instructions: the legacy index line, and the project details block a second time'
created: 2026-12-29
entry_kind: friction
friction_kind: other
log:
- '2026-12-29 inbox created codescout:e617abb0-2813-43ef-9fc7-99fef57f2ad2'
severity: low
status_since: 2026-12-29
tool: workspace
---

**What happened:** an agent in the middle of a task gets texts that are for the operator or that it already has.

- `workspace(activate)` prints `legacy index .codescout/embeddings/project.db: Run codescout migrate-memories ...` each time. It is a chore of the operator: an agent either interrupts for it or learns to skip warnings in this output.
- Seen 2026-12-29: `Project Status (details)` with the whole `Custom Instructions` came with the first overflow of the session, and again with an `activate` of the same project (about 2 KB each).
- The memory names arrive in the session-start hook and again in the first of these blocks.

**Fixed already:** the `repo_name_unconfirmed` line is gone once `.codescout/repo.toml` exists, and a read-only activation never carries it (aa66c739f).

**Fix, to decide:** the legacy line once per server or only in `codescout doctor`-like output; no details block for a project whose block this session already got; no memory names when the hook listed them (`activate` leaves them out already for the start project).
