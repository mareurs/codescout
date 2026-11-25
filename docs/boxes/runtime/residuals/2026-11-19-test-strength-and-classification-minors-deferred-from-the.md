---
kind: entry
status: done
title: Test-strength and classification minors deferred from the door-usage reviews
closed: 2026-11-20
created: 2026-11-19
direction: code-mode
entry_kind: residual
log:
- '2026-11-19 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-11-20 open -> done codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
source: docs/research/2026-11-19-door-usage-sdd-ledger.md
status_since: 2026-11-20
---

**What is open.** The reviews of the door-usage work (plan `docs/superpowers/plans/2026-11-18-door-records-usage.md`, landed at `455ec3f7c`) left these Minor items deferred, each judged not to ship wrong behaviour today. The full ledger with the reasons: `docs/research/2026-11-19-door-usage-sdd-ledger.md`.

- `src/usage/door.rs`: the stored `error_msg` of a recoverable error is asserted by prefix; a librarian error with a hint (stored as `m — hint: h`) is untested. The `err_family` computed with `"doc"` against `"call:doc"` survives as a mutation because no rule of `normalize_err_family` keys on `doc` (the tool-keyed rules are read_file, symbols, read_markdown, edit_markdown and memory); the first `doc`-scoped rule makes it matter. `BACKFILL_UNCLASSIFIED_SQL` in `src/usage/db.rs` classifies door rows with `tool_name = 'call:doc'`, so write path and backfill disagree the day such a rule exists (strip `call:` there).
- The librarian-to-host recoverable-error mapping lives twice (`classify_door_error` in `door.rs` and `bridge_recoverable_error` in `adapter.rs`): one function would leave one site. An `Ok(Value)` with a top-level `error` key is recorded as `success`; no live tool does that today (the only `json!({"error"})` is nested in `reindex.rs`).
- `tests/cli_call.rs`: no test of the `current_project == None` branch (`--project` to a missing directory); the eight-doors test does not check each row's outcome; the empty-session-id filter runs in `call.rs` and in `door.rs` (one site is enough, the tested one is in `door.rs`).
- Probes: the dirty-count query of `scripts/friction-probe.py` survives removal of its door filter because the fixture's door rows have `codescout_dirty: 0`; door failures are invisible to friction-probe and predicate-candidates by design (a door-only view is a separate question, carried by the parked `measure-usage` steps).
- Door checkpoint tests: `the_checkpoint_runs_with_full_sync` cannot see the order of `synchronous = FULL` and the checkpoint (a mutant that swaps them survives; killing it needs rusqlite's trace feature or `strace`); a `journal_mode` pragma added to `open_db_door` is a no-op on a WAL file and survives; `insert_record` and `open_db_door` are `pub` where `pub(crate)` would do (the library crate is not published); on a rollback-journal file the lean settings do not apply as documented (every server open sets WAL again).
- `prune_candidates` in `src/mcp_resources/tool_usage.rs` has a doc comment saying "known tools" while it does not check the registered set (predates the work).

**What would close it.** One pass that picks the items worth a test and deletes the rest from the list; the `err_family` and backfill item first, because it becomes a wrong classification the day a `doc` rule is added.
