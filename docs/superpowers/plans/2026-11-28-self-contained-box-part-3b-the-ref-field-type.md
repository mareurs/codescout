# The `ref` Field Type (self-contained box, part 3b) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A collection readme can declare a field of type `ref` (a key of an entry in another collection, with an optional status list); every write that sets such a field is refused when the value does not hold, and `check` flags a value that stopped to hold.

**Architecture:** `FieldType::Ref` joins the field types in `src/librarian/lifecycle/schema.rs`. One new module, `src/librarian/lifecycle/refs.rs`, holds the whole rule: it loads the target collection with `resolve` + `load_collection_dir` and returns problems and normalized fields. The two librarian handlers that every route reaches, `entry_mode` and `entry_update`, call it before they write. `check` calls it for every live entry through a new `Findings.refs` list, as part 2 did with `files`.

**Tech Stack:** Rust; `serde_json` values; no new dependency.

**Spec:** `docs/superpowers/specs/2026-11-28-ref-field-type-design.md` (commit `08847ed17`). Parent: `docs/superpowers/specs/2026-11-27-self-contained-box-design.md`. First user: the box `extraction-eval` of `extended-crawler`.

## Global Constraints

- Readme shape: `fields: {case_set: {type: ref, to: live-cases, status: [labelled], many: true}}`. `to` is anything `collection::resolve` takes; `status` and `many` are optional (`many` default false).
- The stored value is the bare entry key (a string; with `many`, a list of strings). `[[key]]` is accepted and stripped; a fragment is not accepted.
- A declared `ref` field is optional: an absent value is no problem.
- The gate checks only the `ref` fields that the write sets. `close`, `now`, a title edit and `promote` are never refused for a `ref`.
- `check` reads every live entry (a status class that is not terminal, as `file_report` defines it); a closed entry is not checked. An archived target entry counts as present.
- The eight lifecycle checks in `CHECK_NAMES` do not change. `check` on a collection with no `ref` field loads no other collection.
- The refusal and the finding use the same `RefProblem` text, one line each, with the remedy; it never names the repository root.
- Agent-facing text states the current situation only, with no history. Iron law of `CLAUDE.md`: lenient, token economy, one rule in one place.
- Not in this plan: number and date types, the commit-order bug of `box new`, box-to-box relation lines, the `extended-crawler` conversion.

## Review Focus

1. A `ref` whose target entry is archived: present, and its status is judged as it stands (Task 2).
2. A `many` field that is empty, or lists one key twice: the empty list holds; each distinct bad key gives one problem (Task 2).
3. A value of the wrong shape (a number, a list on a non-`many` field): `evaluate` ignores it and the existing `FieldType` problem reports it; no panic (Task 2).
4. A `to` that names no collection, or a bare name two boxes hold: one `TargetCollection` problem that names the candidates, and the write is refused (Tasks 2, 3).
5. A `status` list that names a status the target does not declare: a finding of the readme at `check` (Tasks 2, 4).

---

### Task 1: `FieldType::Ref` in the readme

**Files:**
- Modify: `src/librarian/lifecycle/schema.rs` (`FieldType`, its `Display`, `parse_fields`), `src/librarian/lifecycle/entry.rs` (`fits`)
- Test: the `tests` modules of both files

**Interfaces:**
- Produces: `FieldType::Ref { to: String, status: Option<Vec<String>>, many: bool }`; `Display` prints `ref to <to>` (with ` in <s1>, <s2>` when `status` is set).

- [ ] **Step 1: Write failing tests.** In `schema.rs`: `a_ref_field_parses_with_to_status_and_many`, and `a_ref_field_needs_to_and_refuses_an_empty_status_a_non_list_status_and_a_non_boolean_many` (each case one `SchemaError` that names the field). In `entry.rs`: `a_ref_value_is_a_string_and_a_many_ref_a_list_of_strings` (a number, a list on a single ref, a string on `many` do not fit; `Value::Null` is skipped as today).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- lifecycle::schema lifecycle::entry` → FAIL (variant missing).
- [ ] **Step 3: Implement** the variant, `Display`, the `Some("ref")` arm of `parse_fields` (the unknown-type message now lists `scalar, enum, list or ref`) and the `fits` arm. Fix every other exhaustive `match` on `FieldType` that the compiler reports (`cargo check --lib`); a catch-all arm is right where the code only handles `Scalar` or `List` (for example `tracker_migration/plan.rs`).
- [ ] **Step 4: Run** the same command → PASS.
- [ ] **Step 5: Commit** `feat(schema): the ref field type in a collection readme`, by pathspec, with the trailer.

### Task 2: the rule, `lifecycle::refs`

**Files:**
- Create: `src/librarian/lifecycle/refs.rs`; register `pub mod refs;` in `src/librarian/lifecycle/mod.rs`
- Test: `tests` module of `refs.rs` (a temp repo on disk, built as `src/librarian/lifecycle/collection/tests.rs` builds one)

**Interfaces:**
- Consumes: `FieldType::Ref` (Task 1); `collection::{resolve, load_collection_dir, LoadedCollection}`.
- Produces:
  - `pub enum RefProblem { TargetCollection { field: String, to: String, reason: String }, NoEntry { field: String, key: String, to: String }, StatusNotAllowed { field: String, key: String, status: String, allowed: Vec<String> }, StatusUndeclared { field: String, to: String, status: String } }` with `Display`: one line, the field, the value, the reason and a remedy that names the target collection.
  - `pub struct Evaluated { pub fields: BTreeMap<String, Value>, pub understood: Vec<String> }`
  - `pub fn evaluate(root: &Path, schema: &CollectionSchema, fields: &BTreeMap<String, Value>) -> Result<Evaluated, Vec<RefProblem>>` — reads only the `ref` fields of `schema` that `fields` holds; returns `fields` with each ref value as a bare key; `understood` holds one line per stripped `[[key]]` (`case_set: [[k]] read as k`).
  - `pub fn schema_problems(root: &Path, schema: &CollectionSchema) -> Vec<RefProblem>` — for each `ref` field: `to` must resolve (`TargetCollection`), and each name in `status` must be a status the target declares (`StatusUndeclared`).

- [ ] **Step 1: Write failing tests**, one per behaviour: `a_key_of_the_target_collection_holds`; `a_missing_key_is_no_entry`; `a_key_of_another_collection_is_no_entry`; `a_status_outside_the_list_is_refused_and_one_inside_holds`; `an_archived_target_entry_counts_and_its_status_is_judged`; `a_wrapped_key_is_stored_bare_and_named_in_understood`; `a_fragment_is_no_entry`; `many_checks_each_key_once_and_an_empty_list_holds`; `a_value_of_the_wrong_shape_is_left_to_the_field_type_check` (no panic, no problem); `an_unresolved_or_ambiguous_to_is_one_target_collection_problem_that_names_the_candidates`; `a_field_that_is_not_a_ref_is_untouched`; `a_collection_with_no_ref_field_reads_no_other_collection` (the target path does not exist and `evaluate` returns `Ok`); `schema_problems_names_an_undeclared_status`; `a_self_reference_loads_the_own_collection`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- lifecycle::refs` → FAIL.
- [ ] **Step 3: Implement.** Load each distinct target once per call; match keys against live and archived entries of `loaded.node().entries`; a load error becomes `TargetCollection` (never a panic). The `understood` line and the `Display` text are the only user-facing strings.
- [ ] **Step 4: Run** the same command → PASS.
- [ ] **Step 5: Commit** `feat(lifecycle): refs, the rule that a ref value names an entry of its target`.

### Task 3: the gate in the two handlers

**Files:**
- Modify: `src/librarian/tools/create_lifecycle.rs` (`entry_mode`), `src/librarian/tools/lifecycle_update.rs` (`entry_update`)
- Test: the `tests` modules of both files; `tests/cli_box.rs` (real binary); one MCP-route test beside the existing `box_set` tests in `src/memory/intent/` (find them with `grep -rn "box_set" src/memory/intent`)

**Interfaces:**
- Consumes: `refs::evaluate`, `RefProblem` (Task 2).
- Produces: `entry_mode` and `entry_update` refuse with `refuse(...)` (exit 2 through the CLI) when `evaluate` returns problems; the stored fields are `Evaluated.fields`; the create result gains `"understood": [...]` only when non-empty.

- [ ] **Step 1: Write failing tests.** Handlers: `entry_mode_refuses_a_ref_that_names_no_entry_and_writes_nothing`; `entry_mode_stores_the_bare_key_of_a_wrapped_one`; `entry_update_refuses_an_unfit_ref_it_sets`; `entry_update_does_not_check_a_ref_it_does_not_set` (a stale `ref` on the entry, a title edit passes); `a_close_and_a_now_are_not_gated`; `promote_into_a_collection_with_ref_fields_is_not_gated` (it files its target with no fields). Real binary, in `tests/cli_box.rs`: `the_real_binary_refuses_a_ref_that_names_no_entry` (exit 2, nothing written, the text names the field and the target collection). MCP: `memory_box_set_refuses_an_unfit_ref_with_the_same_text` (same text as the CLI test).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- librarian::tools memory::intent` and `scripts/with-slot.sh cargo test --test cli_box -- ref` → FAIL.
- [ ] **Step 3: Implement.** In `entry_mode`, call `evaluate(root, loaded.schema(), &input.fields, &mut Targets::new())` after the collection loads and before `new_entry`. In `entry_update`, call it with the `Some` values of `extra.fields` (a `None` deletes: skip), after `load_collection_dir` and before `update_entry`, and pass the normalized values on. Confirm by reading that `box_add`, `box_set` and `box_close_with` in `src/memory/intent/boxes.rs` reach these two handlers; name in the report any route that does not.
- [ ] **Step 4: Run** the same commands → PASS.
- [ ] **Step 5: Commit** `feat(boxes): a write that sets a ref is refused when the ref does not hold`.

### Task 4: `check` flags a ref that stopped to hold

**Files:**
- Modify: `src/cli/boxes/check.rs` (`Findings.refs`, `is_empty`, the findings list near `("files", &f.files)`, both JSON objects, the builder near `files: file_report.findings`); `.codescout/harness.md` (a `ref` line beside the `files:` block)
- Test: `tests` module of `check.rs`; `tests/cli_box.rs`

**Interfaces:**
- Consumes: `refs::{evaluate, schema_problems, Targets}`. `Targets` is the caller-owned cache of loaded target collections (`&mut Targets` is the last parameter of both functions): `check` builds one per run and passes it to every call; a write builds one. A `RefProblem` is printed through its `Display` (the `TargetCollection` reason holds problem and remedy), never through a field.
- Produces: `Findings.refs: Vec<String>` (label `refs`, key `refs` in the JSON); a finding makes `check` exit 1.

- [ ] **Step 1: Write failing tests.** `check_flags_a_ref_whose_target_left_the_allowed_status` (a statistics entry cites a case; the case leaves `labelled`; exit 1, text names entry and field); `check_flags_a_ref_to_a_missing_key`; `check_does_not_read_a_closed_entry`; `check_flags_a_ref_field_whose_to_is_unresolved_or_names_an_undeclared_status` (once per collection, not per entry); `check_on_a_collection_without_a_ref_field_adds_nothing`. Real binary: `the_real_binary_exits_1_when_a_cited_case_is_no_longer_labelled`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- boxes::check` and `scripts/with-slot.sh cargo test --test cli_box -- labelled` → FAIL.
- [ ] **Step 3: Implement.** One function in `check.rs` maps the live entries of `loaded.node()` through `evaluate` (their `meta.fields`) and `schema_problems` through `Display`; it returns the lines for `Findings.refs`. Add the harness line: the readme shape of a `ref` field and what `check` says.
- [ ] **Step 4: Run** the same commands plus `scripts/with-slot.sh cargo test --lib -- lifecycle:: boxes::` → PASS.
- [ ] **Step 5: Commit** `feat(boxes): check flags a ref that stopped to hold`.

## After the tasks

The final review reads the whole branch. Before merge: rebase onto `experiments`, run the gate once (`./scripts/gate.sh`), then tell the peer session that the `ref` type exists, with the YAML shape of the spec.
