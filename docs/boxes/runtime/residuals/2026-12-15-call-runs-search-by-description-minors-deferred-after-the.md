---
kind: entry
status: open
title: 'call runs search_by_description: minors deferred after the 2026-12-14 review (cheap context, door)'
created: 2026-12-15
entry_kind: residual
log:
- '2026-12-15 open created codescout:b234005c-d739-4920-8432-b11d2aa3cb10'
status_since: 2026-12-15
---

Merged on experiments at 4586a018c (spec `docs/superpowers/specs/2026-12-14-call-runs-server-tools-design.md`). The ledger of that run was deleted with its worktree before the archive rule existed; these are the minors it held.

- The cheap context (`Agent::new_without_walk`) logs a false WARN for a `[[project]] root = "."` snapshot: `declared_projects_only` merges into an empty list.
- `needs_member_list` in `src/cli/call.rs` misses `--text /project_id` (the pointer form), so that call gets the cheap context and unlifted member-relative paths.
- `declared_member_id` can differ from `workspace_member_id` when a farther ancestor declares the directory, or a hand-edited declared id collides with a walk-found id.
- `needs_member_list` is search-specific but is applied to the whole `SERVER_CALLABLE` family.
- Test gaps: no test binds `needs_member_list` into `server_outcome`; the `--project` test does not tell a context built from the cwd; the `\t` case depends on the machine.
- The "no tree walk" doc comment is slightly inaccurate: a declared entry with empty `languages` runs `scan_languages_by_dominance`.
- `codescout box` writes still print a hint that names `codescout call doc`.
- The reviewer's three runs wrote usage rows 607631, 607633 and 607636 (`call:search_by_description`) into the main checkout's `usage.db`; nothing was deleted.

**Done when:** each item is fixed or the operator decides to keep it.
