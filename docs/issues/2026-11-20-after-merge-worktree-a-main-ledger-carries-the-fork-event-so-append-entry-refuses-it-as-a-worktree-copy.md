---
id: '8a2aad232864465d'
kind: bug
status: open
title: After merge_worktree, a main ledger carries the shadow's worktree_fork event, so append_entry refuses it as a worktree copy
owners:
- marius
tags:
- cluster/unclassified
closed: null
opened: 2026-11-20
related: []
severity: medium
unverified: The 55-row count is of main rows with a self-named fork event; how many are prose ledgers that take append_entry, and whether is_worktree_shadow misreads them in a worktree session, was not checked.
---

# BUG: after merge_worktree, a main ledger carries the shadow's worktree_fork event, so append_entry refuses it as a worktree copy

## Summary

`merge_worktree` re-points the shadow's `worktree_fork` event onto the main row on purpose, as an audit trail. `has_fork_record` (added by the fix of `docs/issues/2026-11-08-is-worktree-shadow-guard-covers-worktree-sessions-only.md`) reads any `worktree_fork` event as the mark of a shadow. So after one worktree merge, `append_entry` on the main ledger is refused with `id allocation is not supported on a worktree's copy of a ledger`, from the main checkout, for good. 55 main rows in 4 repositories carry such an event today.

## Class fit

`cluster/guard-narrower-than-its-name` does not fit: the guard is wider than its name, not narrower. This is a record written by one feature (the merge keeps the fork event as history) and read with another meaning by a later guard (the fork event marks a shadow), so it carries `cluster/unclassified`. The merge already fixed the same clash for the other half of the fork record, the `worktree_of` link, and missed the event.

## Symptom (Effect)

Measured 2026-11-20 at `83981423a`, main-checkout session, MCP:

```
doc(action="append_entry", id="01291679a5ee4707", id_prefix="CAP", title=..., body=..., anchor_heading="CAP-N — <title>", ...)
{"ok": false, "error": "append_entry: id allocation is not supported on a worktree's copy of a ledger",
 "hint": "This id names a worktree shadow of a main ledger. An entry id is ledger-wide state and must key to the main tracker: pass the main row's id with `workspace=<main root>`."}
```

The id is the main row: `codescout call doc '{"action":"find","filter":{"rel_path":{"eq":"docs/trackers/capability-proposals.md"}},"scope":"all"}'` returns one row, `abs_path` `/home/marius/work/claude/codescout/docs/trackers/capability-proposals.md`. The hint's remedy (the main row's id) is the id that was passed, so no call can follow it.

## Reproduction

1. Fork a prose ledger in a linked worktree (any `doc` write there that calls `resolve_write_target`), then `librarian(action="merge_worktree", root=<worktree>)`.
2. From the main checkout, `doc(action="append_entry", id=<main id>, id_prefix=..., title=..., body=..., anchor_heading=...)`.
3. Refused as above.

## Environment

Linux, codescout 0.15.0 release built 2026-11-20 16:23, branch `experiments`, catalog `~/.local/share/librarian/catalog.db`.

## Root cause

- `src/librarian/tools/merge_worktree.rs` `merge_one`: deletes the shadow's `worktree_of` link before `graft::repoint_history`, with a comment that explains why (otherwise main becomes a shadow of itself), then calls `graft::repoint_history`, whose comment says it re-points events "fork event included, as audit trail". `src/librarian/catalog/graft.rs`: `UPDATE events SET artifact_id=?1 WHERE artifact_id=?2`.
- `src/librarian/tools/worktree.rs` `has_fork_record`: `SELECT COUNT(*) FROM events WHERE artifact_id = ?1 AND kind = 'worktree_fork'` > 0 means a fork, whatever the event's `main_id`.
- `src/librarian/tools/append_entry.rs`: refuses when `has_fork_record(cat, &row)` is true, after the `current_project` block.

Measured 2026-11-20: the main row `01291679a5ee4707` has a `worktree_fork` event of 2026-11-19 16:46 with `"main_id":"01291679a5ee4707"` and branch `feat/memory-intent-core-20261119`, and a `worktree_merge` event of 2026-11-20 04:13 (`sqlite3 -readonly` on the catalog). The rest of the mechanism is read from the code, not run step by step.

## Evidence

Main rows whose own `worktree_fork` event names them as `main_id` (2026-11-20, `SELECT ... FROM artifact a JOIN events e ON e.artifact_id=a.id AND e.kind='worktree_fork' WHERE json_extract(e.payload,'$.main_id')=a.id`): 55 rows. 46 in this repository (among them `docs/trackers/capability-proposals.md`, `docs/trackers/issue-clusters.md`, three `docs/trackers/issue-clusters/IC-*.md` files, the albert-feedback readme and eight of its entries, specs, plans, ADRs and bug files), 1 in `mirela/backend-kotlin` (`docs/trackers/solver-probes.md`), 4 in `personal/6-origins/website`, 5 in `stefanini/southpole/MRV-poc` (among them `docs/trackers/eval-hub.md`). Which of them are prose ledgers that take `append_entry` was not counted.

## Hypotheses tried

1. **Hypothesis:** the row is a real worktree shadow and the main row has another id. **Test:** `find` by `rel_path` with `scope=all` through the door. **Verdict:** rejected; one row, main path.
2. **Hypothesis:** a `worktree_of` link marks it. **Verdict:** not checked by query (the table name was wrong in the first probe); the merge code deletes that link before re-pointing, so the event alone explains the refusal.

## Fix

Not started. Two candidate fixes, both small:

- `has_fork_record` counts a `worktree_fork` event only when its payload's `main_id` differs from the row's own id (an event re-pointed onto its main says `main_id` = self). This also repairs the 55 rows with no data change.
- Or `merge_one` stops re-pointing the fork event (deletes it, or re-kinds it). This loses the audit trail the comment keeps on purpose, and does not repair the 55 rows.

The first one is the likely choice. A test: merge a forked prose ledger, then `append_entry` on the main row succeeds; a mutant that drops the `main_id` test must turn it red.

## Tests added

None yet.

## Workarounds

Write the section and the index row with `doc(action="update")` `body_edits`, and raise the frontmatter high-water mark (`extra.entry_high_water_<PREFIX>`) in the same call. This skips the allocator's atomicity, so it is safe only while no peer allocates in the same ledger.

## Resume

Write the failing test in `src/librarian/tools/append_entry.rs` tests next to `prose_allocation_is_refused_on_an_event_only_worktree_shadow`: a main row with a `worktree_fork` event whose `main_id` is the row's own id must allocate. Then change `has_fork_record` in `src/librarian/tools/worktree.rs`, and check the other callers of `has_fork_record` (`is_worktree_shadow`) for the same reading.

## References

- `docs/issues/2026-11-08-is-worktree-shadow-guard-covers-worktree-sessions-only.md` (the fix that added `has_fork_record`)
- `src/librarian/tools/merge_worktree.rs` (`merge_one`), `src/librarian/catalog/graft.rs` (`repoint_history`), `src/librarian/tools/worktree.rs` (`has_fork_record`), `src/librarian/tools/append_entry.rs`
