# A box verb that edits an anchored entry records it in its usage row: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** a box verb that edits an entry of an anchored kind adds an `entry` object to the `input_json` of its `call:box` usage row.

**Architecture:** one new module `src/cli/boxes/entry_facts.rs` takes a snapshot of the entry before the verb runs and builds the object after. `run()` in `src/cli/boxes/mod.rs` calls it, and `record_box_run` adds the object to the row's input. The anchor check that `own_reasons` holds inline moves into one function that both callers use.

**Tech Stack:** Rust, `serde_json`, the lifecycle loaders (`load_collection_lenient`), `usage::door::record_run`, `cargo test` with `tests/cli_box.rs`.

**Spec:** `docs/superpowers/specs/2026-11-26-law-edit-usage-row-design.md`

## Global Constraints

- No new table, no new column and no new tool name. The row stays `call:box`.
- The verbs are exactly `edit`, `now`, `reaffirm`, `close` and `supersede`. `add` is not logged.
- The object keys are exactly `kind`, `status_from`, `status_to`, `anchors_before` and `anchors_after`. An anchor state is one of `none`, `fresh`, `stale`.
- No kind name is hard-coded. An entry is logged when its kind is in `CollectionSchema::anchored()` (`src/librarian/lifecycle/schema.rs:194`).
- stdout, stderr and the exit code of a run do not change. Any failure of the snapshot or the object leaves the row as it is today.
- No `usage.db` means no row, as today.
- Tests that start `codescout` hand the environment to the child with `Command::env` (`docs/conventions/test-env-isolation.md`).
- Every code commit subject ends with `(law-edit usage row, Task N)`. Nothing is pushed.
- Write all text in English.

## Review Focus

- The entry reference matches no entry, or two: no `entry` object, the row as today.
- The verb is refused (exit 2): the row is written and `status_to` equals `status_from`.
- The verb moves the entry out of its place, so the after-lookup fails: `status_to` and `anchors_after` are `null`, the before facts stay.
- An anchor target is deleted: the state is `stale`.
- The key is absent (the root form) or the collection cannot be loaded: no `entry` object, no panic.

## File structure

- Create `src/cli/boxes/entry_facts.rs`: the snapshot and the object (Task 2).
- Modify `src/librarian/lifecycle/timeline/mod.rs`: extract `anchor_reasons` (Task 1).
- Modify `src/cli/boxes/mod.rs`: declare the module, call it from `run`, extend `record_box_run` (Task 3).
- Modify `tests/cli_box.rs`: the row tests (Task 3).
- Modify `docs/PROBES.md`: one sentence and the query (Task 4).

---

### Task 1: Extract the anchor check

**Files:**
- Modify: `src/librarian/lifecycle/timeline/mod.rs` (`own_reasons`, about line 187)

**Interfaces:**
- Produces: `pub fn anchor_reasons(meta: &EntryMeta, hash: &dyn Fn(&AnchorTarget) -> AnchorState) -> Vec<Reason>`: the reasons `AnchorChanged` and `AnchorGone`, in anchor order, with no citation reasons.

- [ ] **Step 1: Write the failing test** `anchor_reasons_names_a_changed_and_a_gone_anchor_and_nothing_for_a_fresh_one` in the `tests` module of `timeline/mod.rs`. Build one `EntryMeta` with three anchors. The `hash` closure returns the stored hash for the first, another hash for the second and `AnchorState::Gone("x".into())` for the third. Assert the result is `[AnchorChanged{target: second}, AnchorGone{target: third, why: "x"}]`.
- [ ] **Step 2: Run it.** Run: `scripts/with-slot.sh cargo test --lib -- anchor_reasons_names`. Expected: FAIL, `anchor_reasons` is not defined.
- [ ] **Step 3: Implement `anchor_reasons`** by moving the `for anchor in &meta.anchors` loop out of `own_reasons`. `own_reasons` calls it first, then keeps its citation loop.
- [ ] **Step 4: Run the timeline tests.** Run: `scripts/with-slot.sh cargo test --lib -- librarian::lifecycle::timeline cli::boxes::timeline`. Expected: PASS, with no other test changed.
- [ ] **Step 5: Commit** `refactor(timeline): extract anchor_reasons from own_reasons (law-edit usage row, Task 1)`, by pathspec.

### Task 2: The snapshot and the object

**Files:**
- Create: `src/cli/boxes/entry_facts.rs`
- Modify: `src/cli/boxes/mod.rs` (`mod entry_facts;`)

**Interfaces:**
- Consumes: `anchor_reasons` (Task 1); `load_collection_lenient(root: &Path, target: &str) -> Result<LoadedCollection, CollectionLoadError>`; `load::hash_in_worktree(root: &Path, t: &AnchorTarget) -> AnchorState`; `EntryNode { key, meta: EntryMeta { entry_kind, status, anchors } }`.
- Produces:
  - `pub(super) const FACT_VERBS: [&str; 5]`
  - `pub(super) struct Snapshot { kind: String, status: String, anchors: &'static str }`
  - `pub(super) fn before(root: &Path, input: &Value) -> Option<Snapshot>`: `input` is the object `usage_input` builds (`key`, `verb`, `args`). It returns `None` unless the verb is in `FACT_VERBS`, the key is a string, the collection loads, `args[0]` names exactly one entry of the collection and that entry's kind is in the schema's `anchored()`.
  - `pub(super) fn object(root: &Path, input: &Value, before: &Snapshot) -> Value`: the `entry` object. It reloads the collection and finds the same entry by key. When it is not found, `status_to` and `anchors_after` are `null`.

- [ ] **Step 1: Write the failing tests** in the new file's `tests` module, on a temp git repo with a box `l` of kind `law` (`anchored_kinds: [law]`, statuses `new`, `in-force`, `dropped`), as `src/cli/boxes/timeline.rs` tests build theirs. Test names and assertions:
  - `before_reads_kind_status_and_a_stale_anchor`: a law with one anchor whose file changed. `before` gives `kind "law"`, `status "new"`, `anchors "stale"`.
  - `before_is_none_for_a_kind_the_box_does_not_anchor`: the same box with an unanchored kind gives `None`.
  - `before_is_none_for_a_verb_outside_the_list_and_for_an_unknown_entry`.
  - `object_has_exactly_the_five_keys_and_null_after_values_when_the_entry_is_gone`.
- [ ] **Step 2: Run them.** Run: `scripts/with-slot.sh cargo test --lib -- cli::boxes::entry_facts`. Expected: FAIL, nothing is defined.
- [ ] **Step 3: Implement the module.** The anchor state of an entry is `none` when `meta.anchors` is empty, `stale` when `anchor_reasons` is not empty, else `fresh`; the hash closure is `hash_in_worktree(root, target)`. Resolve `args[0]` with the same entry resolution the verbs use (read `reaffirm_subject` in `src/cli/boxes/write.rs`, about line 1911, and reuse its resolver; do not write a second one).
- [ ] **Step 4: Run them.** Expected: PASS.
- [ ] **Step 5: Commit** `feat(box): the snapshot and the entry object of an anchored entry (law-edit usage row, Task 2)`, by pathspec.

### Task 3: Wire the row

**Files:**
- Modify: `src/cli/boxes/mod.rs` (`run` at about line 1128, `record_box_run` at line 1057)
- Test: `tests/cli_box.rs`

**Interfaces:**
- Consumes: `entry_facts::before`, `entry_facts::object` (Task 2); `project_root(args, cwd)`; `usage_input(args) -> Option<Value>`; the helper `with_usage_db(&fx)` of `tests/cli_box.rs`.
- Produces: `record_box_run` gains the parameter `before: Option<entry_facts::Snapshot>`. When it is `Some`, the `input` it writes holds `"entry": entry_facts::object(root, &input, &before)`.

- [ ] **Step 1: Write the failing tests** in `tests/cli_box.rs`, on a fixture with a law box that has a stale anchored law, using `with_usage_db`. Each reads the last `call:box` row with `rusqlite` or `sqlite3` as the existing usage tests do:
  - `an_edit_of_a_stale_law_records_the_entry_in_its_usage_row`: `$.entry.kind = "law"`, `anchors_before = "stale"`, both statuses present.
  - `reaffirm_of_a_stale_law_records_fresh_after`: `anchors_after = "fresh"`.
  - `a_refused_edit_of_a_law_still_writes_a_row_with_equal_statuses`.
  - `a_verb_on_an_unanchored_kind_writes_the_row_without_an_entry_object`.
  - `without_a_usage_db_the_run_writes_no_row_and_prints_the_same`: stdout and exit code equal those of the run with a database.
- [ ] **Step 2: Run them.** Run: `scripts/with-slot.sh cargo test --test cli_box -- usage_row`. Expected: FAIL.
- [ ] **Step 3: Implement.** In `run`, after `moved` and before the verb runs, call `project_root(&args, &cwd)` and `usage_input(&args)`, then `entry_facts::before`. Pass the result to `record_box_run`, which adds the object to `input` before `record_run`.
- [ ] **Step 4: Run them, then the whole file.** Run: `scripts/with-slot.sh cargo test --test cli_box`. Expected: PASS for all.
- [ ] **Step 5: Commit** `feat(box): a verb on an anchored entry records the entry in its usage row (law-edit usage row, Task 3)`, by pathspec.

### Task 4: Document, gate, close

**Files:**
- Modify: `docs/PROBES.md`

- [ ] **Step 1: Add one sentence** to the `usage.db` rows of `docs/PROBES.md`: since this change a `call:box` row of `edit`, `now`, `reaffirm`, `close` or `supersede` on an anchored entry holds an `entry` object in `input_json`. Add the query `select called_at, json_extract(input_json,'$.entry.status_from'), json_extract(input_json,'$.entry.anchors_before') from tool_calls where json_extract(input_json,'$.entry.kind') = 'law'`, and the blind spot: the pre-run read is not atomic against a peer's write, and an edit outside codescout leaves no object.
- [ ] **Step 2: Run the gate.** Run: `./scripts/gate.sh`. Expected: it ends green.
- [ ] **Step 3: Live check after the rebuild.** Run one `codescout box laws edit` on a law, then `sqlite3 -readonly .codescout/usage.db "select input_json from tool_calls where tool_name='call:box' order by id desc limit 1"`. Expected: the object is there.
- [ ] **Step 4: Commit** `docs(probes): the entry object of a box usage row (law-edit usage row, Task 4)`, by pathspec.
