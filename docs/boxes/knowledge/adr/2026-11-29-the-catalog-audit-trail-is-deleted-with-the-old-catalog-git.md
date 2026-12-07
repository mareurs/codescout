---
kind: entry
status: accepted
title: The catalog audit trail is deleted with the old catalog; git history, commit trailers and the usage log answer who changed what
anchors:
- src/librarian/writers_boundary_tests.rs#the_live_code_names_no_audit_trail sha256:219b227c58f4610f84f6cdf71e61ea4ffece220bc5c7e444757579e6c4258aeb
confidence: high
created: 2026-11-29
entry_kind: decision
log:
- '2026-11-29 accepted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-04 accepted confirmed codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
source: operator, 2026-11-30
status_since: 2026-12-04
---

**Decision:** The catalog audit trail is deleted in E8: the `catalog_audit` triggers, the host id and shard writer, the `librarian(action="audit_log")` action and doctor's audit block. The committed shards in `.codescout/audit/*.jsonl` stay in git as read-only history that no code reads.

**Scope:** The audit code under `src/librarian/catalog/audit/` (`mod.rs`, `shard.rs`, `host.rs`), `src/librarian/tools/audit_log.rs`, the `audit_log` action of `librarian`, the audit health block and the `unexported_count` line of `doctor`, the `catalog_audit` query in `src/cli/doctor.rs`, the best-effort shard fold-in of `reindex`, and `tests/audit_shards_cross_machine.rs`. Not covered: the `.codescout/audit/*.jsonl` files (kept, not deleted), `usage.db` (not part of the catalog), and the time of the deletion slice (the E8 roadmap sets it).

**Context:** 2026-11-30, after E7e-5 (`experiments` at `b835062be`). The spec `docs/superpowers/specs/2026-09-01-catalog-audit-trail-design.md` built the trail for one failure: catalog rows for files on disk vanished between sessions and no instrument could name the process that deleted them. The trail watches seven tables of the old catalog (`artifact`, `artifact_augmentation`, `events`, `artifact_link`, `entry_cite`, `commits`, `worktree_registration`) with SQLite triggers, and an export reads `catalog_audit` and the `artifact` table to attribute each row to a repository. All seven tables go with the old catalog, and the export needs the database, so no part of the writer survives it. The derived index is a cache rebuilt from committed files, and a trail of a rebuildable cache records nothing a person needs. The operator decided on 2026-11-30: "delete it and record it in adr". Measured the same day, read-only, in `.codescout/usage.db` (`tool_calls`, 2026-10-30 to 2026-11-29, 275,381 calls in 1,204 sessions): 8 real `librarian(action="audit_log")` calls in 3 sessions; 7 came from one session on 2026-11-15 within six hours, the day the plan "audit_log resume cursor" was created, and one on 2026-11-17; none after that, 12 days, while `doc` and `librarian` got about 22,800 calls. The committed shards in git hold 76,890 lines (27 MB) from three hosts, about 93% from `ripper-65e654`, last committed in `d9d6f24ce` (2026-10-16); the main checkout's working tree holds further uncommitted rows (its newest shard file was written on 2026-11-22), and whether to commit them is an operator decision. The window starts at the oldest row of `usage.db`, so use before 2026-10-30 is not measured.

**Alternatives considered:**
- Keep `audit_log` as a read-only action over the committed shards (`read_shards` needs no database). Lost: nothing can extend that history, so the action is half alive; it keeps a place in the tool surface and its character budget for a feature with no measured user.
- Move the trail onto the derived index. Lost: the index is rebuilt from files, so its rows are not the record of anything; the failure the trail answered (a row deleted by an unknown process) cannot happen to a derived row.
- Export a new committed log of file changes. Lost: git already records every change to a committed file, so this would be a second record of one fact.

**Consequences:**
- Now easier: E8 deletes about 4,600 lines of audit code (`audit/mod.rs` 1,280, `shard.rs` 2,553, `host.rs` 795) and the triggers, with no host-id or watermark state to keep; a fresh catalog file's `catalog_meta` has no audit keys (an old machine file keeps its own); one action leaves the tool surface and its budget.
- Now harder: there is no record of a write that bypasses codescout (the trail answered "an unknown writer deleted 12 rows at 03:12" with actor `unknown`); old-catalog history across machines cannot be queried except by reading the jsonl files by hand.
- What answers "who changed what" instead: `git log` and `git blame` for committed files; the `Session-Id:` trailer of a commit; `usage.db` for the tool calls of one machine (time, session, tool, input, effect class; local, not in git).

**Change scenarios absorbed:** The old catalog, its tables and its triggers go in E8 (slices E8-1 to E8-5 of the roadmap) without a feature left that depends on them; the machine-wide `catalog.db` can be removed without a stranded audit store.

**Revisit-when:** A file or entry is lost or changed and neither `git log`, the commit trailers nor `usage.db` can name the session, or a need appears to detect writes that bypass codescout.

**Anchored:** E8-3 deleted `src/librarian/catalog/audit/`. The decision is anchored at `src/librarian/writers_boundary_tests.rs#the_live_code_names_no_audit_trail` (see Reaffirmed).

**Evidence:** `src/librarian/catalog/audit/mod.rs` (`AUDITED_TABLES`, the seven audited tables), `src/librarian/catalog/audit/shard.rs` (the export reads the database), `docs/superpowers/specs/2026-09-01-catalog-audit-trail-design.md`, and the measurements above (`.codescout/usage.db`, read-only, 2026-11-30).

## Reaffirmed

2026-12-04: E8-3 deleted the trail's code: src/librarian/catalog/audit/, tools/audit_log.rs, the audit_log action, the trigger installs and doctor's audit block. A fresh catalog has no audit table. The anchored guard fails when code outside its holders names the trail.

## Amendments

**2026-12-07: the committed shards leave git.** The operator decided to rewrite the history of the public repositories to remove machine and client details. The five shards in `.codescout/audit/` hold 76,890 catalog rows that name hosts and the paths of files in other repositories on the machine, and the replacement rules of the rewrite clean only the terms they list. So the shards are untracked, `/.codescout/audit/` is ignored, the `merge=union` rule in `.gitattributes` is removed, and the rewrite removes the shards from every commit. The decision to delete the trail's code is unchanged. A copy of the shards stays on the operator's machine, outside every repository.
