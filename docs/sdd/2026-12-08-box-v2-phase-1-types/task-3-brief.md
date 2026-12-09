### Task 3: The lifecycle belongs to the entry's type

**Files:**
- Modify: `src/librarian/lifecycle/entry.rs` (`EntryProblem`, `validate_entry`), `src/librarian/lifecycle/write.rs` (`WriteProblem`, `apply_status`)
- Modify the six readers of `schema.initial_status` that know the entry's kind: `src/librarian/lifecycle/write.rs:757` (`render_entry`), `:927` (`new_entry`), `src/cli/boxes/promote.rs:660` (`target_planned`), `src/cli/boxes/write.rs:1235` (`file`), `src/librarian/tools/create_lifecycle.rs:328` (`entry_mode`), `src/memory/intent/boxes.rs:288` (`file_entry_in`) — each becomes `schema.initial_for(<kind>)`. `src/cli/boxes/open.rs` keeps `initial_status` (the card's collection default).
- Modify: `src/librarian/tracker_migration/plan.rs` `write_problem_text` (new arm).
- Test: `src/librarian/lifecycle/write/tests.rs`, `src/librarian/lifecycle/entry.rs` tests, `src/cli/boxes/write.rs` tests

**Interfaces:**
- Consumes: `CollectionSchema::{kind_statuses, initial_for}` (Task 2).
- Produces: `EntryProblem::StatusNotOfKind { status: String, kind: String, allowed: Vec<String> }` and `WriteProblem::StatusNotOfKind { .. }` with the same fields; message `status "fixed" is not a status of kind "task"; its statuses: open, taken, blocked, done, dropped, superseded`.

Rule: when `schema.kind_statuses` has the entry's kind and the status is not in that set, report `StatusNotOfKind`; a kind absent from `kind_statuses` (legacy) is checked as today only.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn a_status_of_another_type_is_refused_in_a_mixed_ledger() {
    // types: [bug, task]; a task entry closed `fixed`.
    let problems = close_in_mixed_ledger("task", "fixed");
    assert!(problems.contains(&WriteProblem::StatusNotOfKind {
        status: "fixed".into(),
        kind: "task".into(),
        allowed: vec!["blocked".into(), "done".into(), "dropped".into(), "open".into(), "superseded".into(), "taken".into()],
    }));
}

#[test]
fn a_new_entry_starts_at_the_initial_status_of_its_kinds_type() {
    // types: [task, decision]; add --kind decision with no status.
    assert_eq!(added_status("decision"), "accepted");
    assert_eq!(added_status("residual"), "open");
}

#[test]
fn a_kind_alias_takes_its_types_lifecycle() {
    // type: law; add --kind gotcha.
    assert_eq!(added_status_in_law_ledger("gotcha"), "new");
}

#[test]
fn validate_entry_reports_a_status_outside_the_kinds_type() {
    let probs = validate_entry(&mixed_schema(), &meta("task", "fixed"));
    assert!(probs.iter().any(|p| matches!(p, EntryProblem::StatusNotOfKind { kind, .. } if kind == "task")));
}
```

`close_in_mixed_ledger`, `added_status`, `added_status_in_law_ledger`, `mixed_schema`, `meta` are test helpers built on the existing fixtures of `write/tests.rs` (`odd_schema` shows how a schema is shaped by hand) with `parse_schema` of a `types:` readme. `allowed` is sorted.

- [ ] **Step 2: Run the tests to verify they fail**

Run: `scripts/with-slot.sh cargo nextest run -p codescout --no-default-features lifecycle::write lifecycle::entry`
Expected: FAIL (`StatusNotOfKind` not found).

- [ ] **Step 3: Add the variants, the check in `validate_entry` and `apply_status`, and switch the six readers to `initial_for`**

- [ ] **Step 4: Run the tests to verify they pass**

Run: `scripts/with-slot.sh cargo nextest run -p codescout --no-default-features lifecycle:: cli::boxes::write cli::boxes::promote`
Expected: PASS.

- [ ] **Step 5: Commit** (pathspec: every file listed above).

#### Task 3, part B: the type supplies the kind, and a typed readme is never given type keys

**Also modify:** `src/librarian/lifecycle/schema.rs`; the sites that pick the kind of an entry that names none (`src/cli/boxes/write.rs` near line 1201, `src/cli/boxes/promote.rs` near line 645, `src/memory/intent/boxes.rs` near line 253, and any such site in `src/librarian/tools/create_lifecycle.rs`); `src/cli/boxes/write.rs` memory setup (the function that adds `memory` to `entry_kinds`, near line 940).

**Produces:** `impl CollectionSchema { pub fn default_kind(&self) -> Option<&str> }`: the first of `entry_kinds` when `types` has exactly one name; else the only kind when `entry_kinds` has exactly one; else `None`. Every site above asks it, so a refusal for a missing kind stays as it is when it returns `None`.

Memory setup edits a readme's type keys. For a typed collection (`types` not empty) it returns no change, so an `add` of a kind the types do not declare takes today's refusal for an undeclared kind and the readme stays byte-identical.

Tests (same TDD steps):

```rust
#[test]
fn an_add_that_names_no_kind_takes_the_first_kind_of_a_one_type_collection() {
    // box of `type: task`: `add --title T` files kind "task".
    assert_eq!(added_kind_without_flag("type: task"), "task");
}

#[test]
fn a_collection_of_two_types_still_asks_for_the_kind() {
    assert_eq!(schema_of("types: [task, decision]").default_kind(), None);
}

#[test]
fn a_memory_add_never_writes_type_keys_into_a_typed_readme() {
    // `add --kind memory` on `type: task`: refused, and the readme bytes are unchanged.
}
```

The third test gets its assertions from the fixtures of the existing memory-setup tests in `src/cli/boxes/write.rs`: the call is refused, and the readme read before equals the readme read after.

A legacy readme with several kinds and no `types` is unchanged by `default_kind`.

