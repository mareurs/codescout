---
kind: entry
status: fixed-verified
title: trackers files source has no way to leave README.md and index.md of the folder out of the records
tags:
- trackers
closed: 2026-12-21
created: 2026-12-21
entry_kind: friction
friction_kind: missing-capability
log:
- '2026-12-21 inbox created codescout:e6a6c9f6-3468-4317-b3d1-de4b6b3f56c4'
- '2026-12-21 inbox -> fixing codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 fixing -> fixed-verified codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
session: e6a6c9f6-3468-4317-b3d1-de4b6b3f56c4
severity: low
status_since: 2026-12-21
tool: trackers
---

**Observed:** A tracker source of `kind = "files"` makes every markdown file of the folder one record. The manual lists only `path`, `kind` and `level` for a source, so no key leaves a file out. In a consumer repository the folder held 20 entry files plus `README.md` and `index.md`. To keep those two from becoming records they were `git mv`-ed into an archive folder and committed before the migration. The archived index still declares the ledger's `entry_prefix`, so `prefix_conflicts` may now report it (not checked).

**Status at 0.15.0:** still shows (source read): `SourceSpec` in `src/librarian/tracker_migration/mapping.rs` (~L63-70) has `path`, `kind`, `level` and `deny_unknown_fields`; no `exclude`, and no special case for a readme or index file was found in `tracker_migration/`.

**Fix wanted:** an `exclude` key on a `files` source, or have `trackers inventory` list a file with no `PREFIX-N` heading as "not a record" and let the mapping send it to the collection readme or drop it, as `sections` does.

**Recovery:** one extra commit moving the two files out before `trackers apply`.

Promoted from a consumer repository's frictions box (filed there 2026-11-27).

## Now

Fix landed in 0549be1e6 on experiments (not pushed, binary not yet rebuilt). Re-verify live after ./scripts/rb.sh and /mcp before closing fixed-verified.

## Closed

Live-verified on rebuilt target/release/codescout (2026-12-21 14:04:57, includes 0549be1e6) in a scratch repo: `codescout trackers apply` with `kind = "files"` and `exclude = ["README.md", "index.md"]` exited 0 and migrated only `ic-1.md` (`README.md` and `index.md` excluded). CLI behavioral friction; verified by live replay rather than a usage.db error-rate probe.
