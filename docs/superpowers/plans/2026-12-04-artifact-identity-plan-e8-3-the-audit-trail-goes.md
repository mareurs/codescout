# The audit trail goes (E8-3) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Delete the audit trail of the old catalog (operator decision O1): the triggers, the shard export, the `audit_log` action, doctor's audit block and the committed shards. (Ruling A is withdrawn: the committed shards and their `.gitattributes` rule STAY in git as read-only history, per O1 and ADR `2026-11-29-the-catalog-audit-trail-is-deleted-with-the-old-catalog-git`.)

**Architecture:** The trail has one writer (SQL triggers that `Catalog::open*` installs) and four readers (`audit_log`, doctor's `audit` block, the `reindex` shard export, and the verb stamp on the dispatch path). Remove the readers first (T1, T2), so that nothing live names `catalog/audit/`. Then delete the directory and the trigger installs (T3). Last, remove the data and the prose (T4; the data half is void: Ruling A is withdrawn and the committed shards stay). Each task compiles and passes its own tests.

**Tech Stack:** Rust, rusqlite, `scripts/gate.sh`.

**Spec:** `docs/superpowers/plans/2026-11-30-artifact-identity-plan-e8-roadmap-the-old-catalog-is-deleted.md` (row E8-3, found-while-executing note on `resolve_actor`, rulings O1, R3).

## Global Constraints

- Cargo only as `TMPDIR=/dev/shm scripts/with-slot.sh cargo ...`. Pass `workspace=<path>` on every codescout call.
- `TOOL_SURFACE_CHAR_BUDGET` (`src/server.rs`) only goes down. Re-measure in T2 with `tool_surface_report_lengths`.
- Agent-facing prompt text states the current situation only: no "was removed", no "formerly".
- `tools/session_key.rs::resolve_actor` stays (live entry-`log` actor). Nothing in this slice touches it.
- The catalog file keeps its `catalog_audit` table and triggers in machine files that already have them. E8-5 deletes the whole catalog; this slice does not migrate or drop them.
- `catalog_meta` writes in the shard export die with the export. `catalog_meta` itself stays (E8-5).
- A call that passes `action=audit_log` gets the ordinary unknown-action refusal. Add no special message.

## Review Focus

- A caller that still passes `audit_log` params (`tbl`, `row_id`, `actor`, `op`, `since`, `until`, `prune_before_ms`, `export`) on another action: it must get `ignored_params`, not a schema error.
- `reindex` output without `audit_export`: no live reader of that key remains (grep before deleting).
- `doctor` on a checkout with no catalog lock: the report must build, and `ctx.catalog` is not locked on the `doctor` path.
- A fresh `Catalog::open` creates no `catalog_audit` table; a catalog that has the table still opens and is read by E8-1/E8-2 code without error.
- The repository's own tracked `.codescout/audit/*.jsonl` and the `.gitattributes` line go together; one without the other leaves a union-merge rule for a file nothing writes, or a file with no rule. (Ruling A is withdrawn: both STAY, per O1 and the ADR.)

---

### Task 1: The live paths stop naming the trail

**Files:**
- Modify: `src/librarian/tools/librarian.rs:13-20` (`stamp_audit_verb`), `src/librarian/tools/artifact.rs:486-490`, `src/cli/audit_doc_refs.rs:100`, `src/cli/doctor.rs:164`, `src/librarian/tools/reindex.rs:235-285`, `src/librarian/tools/doctor.rs:707-790`, `src/librarian/catalog/mod.rs:836-850` (`set_audit_verb`)
- Test: the existing tests of `reindex` and `doctor`; one new guard (below)

**Interfaces:**
- Consumes: nothing from earlier tasks.
- Produces: no live module outside `src/librarian/catalog/audit/`, `tools/audit_log.rs` and `catalog/mod.rs` names `catalog::audit`, `set_audit_verb`, `stamp_audit_verb` or `shard::export`. T2 and T3 rely on it.

- [ ] **Step 1: Write the failing guard** `the_live_code_names_no_audit_trail` next to `the_live_writers_touch_no_old_catalog`. It scans `src/` (skipping `catalog/audit/`, `tools/audit_log.rs`, `catalog/mod.rs`, `catalog/migrate_v6.rs` and test files named in T2/T3) for the strings `set_audit_verb`, `stamp_audit_verb` and `audit::shard`. Expected: FAIL naming the sites above.
- [ ] **Step 2: Delete** `stamp_audit_verb` and its three callers (`artifact.rs`, `cli/audit_doc_refs.rs`, `cli/doctor.rs`), then `Catalog::set_audit_verb`. The dispatch path in `artifact.rs` then takes no catalog lock.
- [ ] **Step 3: Delete** the `audit_export` block and the `"audit_export"` key of the `reindex` result in `reindex.rs`. Before deleting, `grep -rn audit_export src tests bundled` and update each reader and test found.
- [ ] **Step 4: Delete** doctor's audit block (`let cat = ctx.catalog.lock()` through `drop(cat)`) and the `audit` key it fills in the report. After it, `doctor` must not lock `ctx.catalog` (R3). Update `doctor` tests that assert the `audit` key; remove `audit` from the `Check`/health summary list and from `docs/manual/src/concepts/catalog-gc.md:27`.
- [ ] **Step 5: Run** `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --lib doctor reindex librarian::tools` and the guard. Expected: PASS.
- [ ] **Step 6: Commit** (exact names; `git commit -m ... -- <paths>`).

### Task 2: The `audit_log` action is deleted

**Files:**
- Delete: `src/librarian/tools/audit_log.rs` (876 lines), `tests/audit_shards_cross_machine.rs` (310 lines)
- Modify: `src/librarian/tools/mod.rs:1074`, `src/librarian/tools/librarian.rs` (description line 59, `enum` line 72, params lines 120-129, dispatch line 161, test lines 346 and 450-475, 640-655), `src/librarian/adapter.rs:219-232, 291-305, 1343`, `src/server.rs` (lines 2611, 8499, 9083, 10587, 12956-13089 census and polarity tests), `src/tools/core/cap_probe.rs:778-790` (`audit_log.default_limit`, `audit_log.max_limit` probe rows; keep the cap-class annotation, ProbeRow and cited-test rule for the rows that stay), `src/librarian/tools/read_gate_tests.rs:112, 676-690`, `src/librarian/tools/g6_sweep_tests.rs:19`, `src/prompts/guides/librarian.md:137, 158`, `src/prompts/guides/librarian-runtime.md:40`
- Modify: `TOOL_SURFACE_CHAR_BUDGET` in `src/server.rs`

**Interfaces:**
- Consumes: T1 (nothing live names the stamp or the export).
- Produces: the `librarian` schema without the eight `audit_log`-only params. `limit` and `confirm` stay (`legibility_scan`, `doctor`); reword their descriptions to name only those actions.

- [ ] **Step 1: Write the failing test** `librarian_schema_has_no_audit_log` in `librarian.rs` tests: the `action` enum has no `audit_log`; `tbl`, `row_id`, `actor`, `op`, `since`, `until`, `prune_before_ms`, `export` are not in `properties`; `doctor` with `tbl: "x"` returns `ignored_params` naming `tbl`. Expected: FAIL.
- [ ] **Step 2: Delete** the module, the dispatch arm, the enum entry and the params. Delete the adapter write-classification arm for `audit_log` and its test rows. Update `server.rs` census and polarity tests to the new action list (read each test; do not just delete a line that a count depends on).
- [ ] **Step 3: Delete** the two `audit_log` probe rows in `cap_probe.rs` and any test that cites them. Run `./scripts/mutation-probe.sh` only if a probe entry in `quality/probes` cites them (check with `codescout box quality/probes list`).
- [ ] **Step 4: Edit** the two guides so they list no `audit_log` row and no audit block of `doctor`.
- [ ] **Step 5: Re-measure** `TOOL_SURFACE_CHAR_BUDGET` with `cargo test --lib tool_surface_report_lengths -- --nocapture`; lower the constant to the measured value plus the existing slack rule in `src/prompts/README.md:90`. Run `tool_surface_under_budget`.
- [ ] **Step 6: Run** `TMPDIR=/dev/shm scripts/with-slot.sh cargo test --workspace --no-default-features` (lean lane). Expected: PASS.
- [ ] **Step 7: Commit.**

### Task 3: `catalog/audit/` and the trigger installs are deleted

**Files:**
- Delete: `src/librarian/catalog/audit/` (`mod.rs` 1099, `host.rs` 795, `shard.rs` 2553 lines)
- Modify: `src/librarian/catalog/mod.rs:793-794, 805-806, 831-832` (the `audit::install` and `audit::install_session` calls in `open`, `open_in_memory`, `open_with_workspace`) and the `mod audit;` line, `src/librarian/catalog/migrate_v6.rs:844-880` (the `AUDITED_TABLES` trigger-count assertion), `src/librarian/catalog/schema.sql:171` (comment), `src/librarian/catalog/artifact.rs:427` (comment names `catalog_health`), `src/librarian/derived/diff.rs:6` (comment), `src/librarian/tools/read_door_tests.rs:1099-1130` (tests that read `catalog_audit`), `src/tools/core/cap_probe.rs:236, 1509` (`catalog_health` marker: re-read; keep only if a live test cites it)

**Interfaces:**
- Consumes: T1 and T2 (no live reader of the trail remains).
- Produces: a `Catalog` that installs no trigger. A machine catalog that already has `catalog_audit` and its triggers keeps them; its triggers fire only on writes, and E8-1 removed the live writes.

- [ ] **Step 1: Write the failing test** `a_fresh_catalog_has_no_audit_table` in `catalog/mod.rs` tests: after `Catalog::open_in_memory`, `sqlite_master` has no `catalog_audit` table and no trigger named `catalog_audit_%`. Expected: FAIL.
- [ ] **Step 2: Delete** the directory and the install calls; fix every compile error the deletion shows (do not stub). `migrate_v6.rs` drops the trigger-count check and its comment block; keep the rest of the migration. Rewrite or delete each `read_door_tests.rs` test that reads `catalog_audit`: the test's purpose, not its mechanism, decides which (state the choice in the commit message).
- [ ] **Step 3: Run** the lean lane and the default lane (`cargo nextest run --workspace --no-default-features`, then `--workspace`). Expected: PASS. `moved_items_are_defined_outside_the_catalog_directory` and `the_live_code_names_no_audit_trail` stay green.
- [ ] **Step 4: Commit.**

### Task 4: The committed shards, the merge rule and the prose go

> **Ruling A is withdrawn.** The committed shards and the `.gitattributes` rule STAY in git as read-only history that nothing reads (O1, ADR `2026-11-29-the-catalog-audit-trail-is-deleted-with-the-old-catalog-git`). Every delete instruction for them below (Files, Produces, Step 1) is void; T4 removed them and reverted the removal (`3427cc62f`). Do not delete any shard in the main checkout either: its uncommitted rows are an operator decision. The prose half of this task stands.

**Files:**
- VOID (Ruling A withdrawn; the shards stay). Delete (git rm, exact names from `git ls-files .codescout/audit`): the tracked `.codescout/audit/*.jsonl` shards; also remove the untracked `.codescout/audit/ripper-65e654-202611.jsonl` and any other local shard
- Modify: `.gitattributes:9-10` (void: the rule stays), `docs/manual/src/concepts/artifact-cutover.md:363, 762, 924`, `docs/manual/src/concepts/statement-validity.md` (grep `audit`), `docs/manual/src/concepts/catalog-gc.md`, `docs/conventions/cross-machine-catalog-resume.md` (grep `audit`), `.codescout/memories/artifact-identity-state.md`

**Interfaces:**
- Consumes: T3 (nothing writes a shard any more).
- Produces: a repository with no live audit code; the committed shards stay as read-only history (Ruling A withdrawn). `src/librarian/cutover/code_refs.rs` keeps `AUDIT_DIR`: the cutover still excludes that path, and E8-6 deletes it. `tests/test_repoint_files.py:88` keeps its fixture path (a generic jsonl log).

- [ ] **Step 1 (VOID: Ruling A withdrawn; the shards and the `.gitattributes` rule stay):** `git rm` the tracked shards by exact names (list them first with `git ls-files .codescout/audit`; the checkout is shared, so stage nothing else) and delete the untracked one. Remove the two `.gitattributes` lines (comment and rule).
- [ ] **Step 2:** Edit the docs so each audit-trail sentence goes or names the current situation. Rewrite the row `doctor` and `audit_log` ids | E8 in `artifact-cutover.md:924`.
- [ ] **Step 3:** Run `rg -n "audit_log|audit trail|catalog_audit|\.codescout/audit"` over `src docs/manual docs/conventions .github bundled scripts` and account for every hit (kept with a reason, or removed).
- [ ] **Step 4: Run the gate once:** `TMPDIR=/dev/shm ./scripts/gate.sh`. Expected: exit 0.
- [ ] **Step 5: Commit.** Update the state memory to "E8-3 merged, next E8-4" only after the merge.

## Rulings (to ratify)

- **Ruling A (withdrawn by the controller during T4):** the plan first deleted the tracked `.codescout/audit/*.jsonl` shards. That contradicts O1 and the ADR `2026-11-29-the-catalog-audit-trail-is-deleted-with-the-old-catalog-git`, which keep the shards in git as read-only history. T4 Step 1 was reverted; the shards and the `.gitattributes` rule stay. The original text follows for the record: the shards are deleted, not archived. They are derived replicas of a catalog that dies in E8-5, and O1 says the trail is deleted. Cost if wrong: the history of who changed which old row is lost; git history keeps the files.
- **Ruling B:** a fresh `Catalog` has no audit table; old machine files keep theirs (T3). Cost if wrong: an old machine file keeps its `catalog_audit` table. Since E8-1 no live path writes the seven audited tables, so that table no longer grows; nothing reads it, and it stays in the file until the operator removes the file (E8-5 deletes the catalog code, not the file).
- **Ruling C:** `action=audit_log` gets the plain unknown-action refusal. Cost if wrong: a caller sees a generic error; no live caller exists (checked in T2 Step 2).
