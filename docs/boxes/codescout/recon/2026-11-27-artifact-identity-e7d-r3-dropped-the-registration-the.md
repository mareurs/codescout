---
kind: entry
status: done
title: 'artifact-identity-e7d: R3 dropped the registration the overlay''s read side still depends on'
closed: 2026-12-24
created: 2026-11-27
entry_kind: friction
log:
- '2026-11-27 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The E7d plan's R3 (a worktree session gets a plain row, no registration) and its stay-list (the read side of the overlay stays until E7e) were each right alone. Together they were wrong: the read side excludes foreign worktree rows only through `reg::active_roots` and dedups twins only through `worktree_of` links, and after R3 nothing writes either. The plan's Review Focus did not name it, the task reviews passed, and the kept tests were green because they seeded a registration first. The whole-branch review found it (old-catalog `context` and `find` returned a document twice).

**What I did:** Ruled option A in the one fix wave: `overlay_exclusions` unions the active registrations with the worktrees git lists for the main checkout (one rule, find.rs calls it), and `session_shadow_pairs` pairs a worktree row with its main row by relative path as well as by link.

**Worth keeping:** When a plan removes the writer of a table and keeps its reader, list every reader and ask what it now sees for NEW data. A test that seeds the table by hand proves only the old data.

## Closed

The work it describes has ended. Overlay and registration work; old store removed. (src/librarian/catalog/ no longer exists (e6b8d3df1))
