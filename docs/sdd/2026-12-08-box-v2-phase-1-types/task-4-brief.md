### Task 4: Natural verbs

**Files:**
- Create: `src/cli/boxes/natural.rs`
- Modify: `src/cli/boxes/mod.rs` (`mod natural;`, `moved`)
- Test: `src/cli/boxes/natural.rs` tests, `src/cli/boxes/mod.rs` tests (end to end through `evaluate_run`/`run`)

**Interfaces:**
- Consumes: `CollectionSchema::{verbs, statuses}` (Task 2), `load_collection` (`src/librarian/lifecycle/collection.rs:172`), `core::is_core`.
- Produces: `pub(super) fn apply(args: BoxArgs, root: &Path) -> BoxArgs`.

Rule: leave `args` as it came unless all hold: `args.root_form` is false; `args.verb` is not a core verb; the key loads as one collection; its `schema.verbs` has the verb; `args.args` holds at least the entry. Then rewrite `<verb> <entry> <rest…>` to:
- `close <entry> <status> <rest…>` when the target status is `terminal`;
- `edit <entry> --status <status> <rest…>` otherwise.

A natural verb wins over a collection script of the same name (the type's verbs are the same in every repository); `open.rs` already lists such a script under "shadowed scripts, never run" once Task 5 counts natural verbs as shadowing. In `moved`, call `natural::apply(args, &root)` after `root::root_form(args)` and before `as_root_verb`, only when `!args.root_form`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn fix_on_a_bug_ledger_becomes_close_fixed() {
    let r = repo_with("bugs/bugs", "title: Bugs\nlifetime: ledger\ntype: bug\n");
    let out = apply(call("bugs/bugs", "fix", &["2026-12-08-x", "--text", "reason", "-"]), r.path());
    assert_eq!(out.verb.as_deref(), Some("close"));
    assert_eq!(out.args, ["2026-12-08-x", "fixed", "--text", "reason", "-"]);
}

#[test]
fn take_becomes_edit_status_because_taken_is_not_terminal() {
    let r = repo_with("bugs/bugs", "title: Bugs\nlifetime: ledger\ntype: bug\n");
    let out = apply(call("bugs/bugs", "take", &["2026-12-08-x"]), r.path());
    assert_eq!(out.verb.as_deref(), Some("edit"));
    assert_eq!(out.args, ["2026-12-08-x", "--status", "taken"]);
}

#[test]
fn a_legacy_collection_is_never_rewritten() {
    let r = repo_with("bugs/bugs", LEGACY_BUGS_README);
    let call = call("bugs/bugs", "fix", &["2026-12-08-x"]);
    assert_eq!(apply(call.clone(), r.path()), call);
}

#[test]
fn a_verb_with_no_entry_is_left_for_the_refusal() {
    let r = repo_with("bugs/bugs", "title: Bugs\nlifetime: ledger\ntype: bug\n");
    let call = call("bugs/bugs", "fix", &[]);
    assert_eq!(apply(call.clone(), r.path()), call);
}
```

Plus one end-to-end test in `src/cli/boxes/mod.rs`: in a temp repository with a `type: bug` collection and one entry that has a `## Fix provenance` section with `no_fix_commit` set, `codescout box bugs/bugs fix <entry>` exits 0 and the entry's status is `fixed`. `repo_with`, `call` and `LEGACY_BUGS_README` follow the fixtures already used by `roles.rs` tests.

- [ ] **Step 2: Run the tests to verify they fail**

Run: `scripts/with-slot.sh cargo nextest run -p codescout --no-default-features cli::boxes::natural cli::boxes::tests::fix`
Expected: FAIL (`natural` not found).

- [ ] **Step 3: Implement `natural::apply` and wire it in `moved`**

- [ ] **Step 4: Run the tests to verify they pass**

Run: `scripts/with-slot.sh cargo nextest run -p codescout --no-default-features cli::boxes`
Expected: PASS.

- [ ] **Step 5: Commit** (pathspec: `src/cli/boxes/natural.rs src/cli/boxes/mod.rs`).

