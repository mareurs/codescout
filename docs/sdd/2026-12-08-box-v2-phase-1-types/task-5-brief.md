### Task 5: The card and the refusals name the type and its verbs

**Files:**
- Modify: `src/cli/boxes/open.rs` (`open_box`), `src/cli/boxes/run_verb.rs` (`run_verb_with` refusal)
- Test: tests of both files

**Interfaces:**
- Consumes: `CollectionSchema::{types, verbs}`; `core::CORE` names.
- Produces (card text, one line after the `kinds:` line, only when `types` is not empty): `type: bug (verbs: fix, mitigate, take, wontfix)`; for two types `types: task, decision (verbs: accept, adopt, block, done, drop, take)`. Card JSON: keys `types` (array) and `type_verbs` (object verb -> status), present only for a typed collection (additive).
- A collection script whose name is a natural verb of the collection's types is listed under `shadowed scripts, never run`, as a script with a core name is today, and is not listed under `own verbs`. Test: a `type: bug` repository with `scripts/fix.py` shows `shadowed scripts, never run: fix`.
- A `type: bug` collection: `add` without `severity` is refused naming `severity` and its values `high`, `med`, `low` (the existing required-field refusal; pin it with a test).
- Refusal of an unknown verb: `box <address> has no verb "<verb>"; its verbs: <own or none>; verbs of its type: <natural or none>; core verbs: add, check, close, decisions, edit, end, find, help, list, now, promote, reaffirm, show, supersede, timeline`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn the_card_of_a_typed_collection_names_its_type_and_verbs() {
    let out = open_card("title: Bugs\nlifetime: ledger\ntype: bug\n");
    assert!(out.contains("type: bug (verbs: fix, mitigate, take, wontfix)\n"), "{out}");
}

#[test]
fn the_card_of_a_legacy_collection_has_no_type_line() {
    assert!(!open_card(LEGACY_BUGS_README).contains("\ntype: "));
}

#[test]
fn an_unknown_verb_is_refused_with_type_and_core_verbs() {
    let reason = not_done(run_verb(&exe, typed_bugs_repo().path(), "bugs/bugs", "lessons", &[]));
    assert!(reason.contains("its verbs: none; verbs of its type: fix, mitigate, take, wontfix; core verbs: add, check, close"), "{reason}");
}
```

Update `a_missing_verb_is_not_done_and_lists_the_verbs_that_exist` (`run_verb.rs:778`): its assertion `ends_with("its verbs: file")` becomes `contains("its verbs: file; verbs of its type: none; core verbs: add")`.

- [ ] **Step 2: Run to verify they fail**

Run: `scripts/with-slot.sh cargo nextest run -p codescout --no-default-features cli::boxes::open cli::boxes::run_verb`
Expected: FAIL.

- [ ] **Step 3: Implement the card line, the JSON keys and the refusal text**

- [ ] **Step 4: Run to verify they pass**

Run: same command. Expected: PASS.

- [ ] **Step 5: Commit** (pathspec: `src/cli/boxes/open.rs src/cli/boxes/run_verb.rs`).

