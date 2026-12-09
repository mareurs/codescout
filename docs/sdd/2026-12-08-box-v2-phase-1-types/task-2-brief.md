### Task 2: A readme names its type(s); `parse_schema` expands them

**Files:**
- Modify: `src/librarian/lifecycle/schema.rs` (`KEY_TYPE`, `KEY_TYPES`, `SCHEMA_KEYS` 27 -> 29, `CollectionSchema`, `SchemaError`, `parse_schema`), `src/librarian/lifecycle/types.rs` (`expand_types`)
- Modify: every literal `CollectionSchema { .. }` construction (14, in `write/tests.rs`, `schema.rs`, `entry.rs`, `cli/boxes/commit.rs`, `collection.rs`, `refs.rs`, `tracker_migration/plan/tests.rs`): add the four new fields, empty.
- Test: `src/librarian/lifecycle/schema.rs` tests

**Interfaces:**
- Consumes: `core_type`, `TYPE_KEYS`, `TypeDef` (Task 1).
- Produces:
  - `pub const KEY_TYPE: &str = "type"; pub const KEY_TYPES: &str = "types";` placed in `SCHEMA_KEYS` right after `KEY_LIFETIME`.
  - New `CollectionSchema` fields: `pub types: Vec<String>`, `pub kind_statuses: BTreeMap<String, BTreeSet<String>>`, `pub kind_initial: BTreeMap<String, String>`, `pub verbs: BTreeMap<String, String>` (all empty for a legacy readme).
  - `impl CollectionSchema { pub fn initial_for(&self, kind: &str) -> &str }` — `kind_initial[kind]`, else `initial_status`.
  - `pub(crate) struct TypeFacts { names, kind_statuses, kind_initial, verbs }` and `pub(crate) fn expand_types(fm: &Frontmatter) -> Result<(Frontmatter, Option<TypeFacts>), Vec<SchemaError>>` in `types.rs`.
  - New `SchemaError` variants: `UnknownType { name: String, known: Vec<String> }`, `TypeKeyBesideType { key: String, types: Vec<String> }`, `TypeAndTypes`, `TypeConflict { what: String, name: String, types: Vec<String> }` (what = `kind`, `status`, `field` or `verb`).

Merge rules of `expand_types` for `types: [a, b, ...]` (and `type: a` as a list of one):
- `entry_kinds`: concatenated in list order; a kind in two types is `TypeConflict{what: "kind"}`.
- `statuses`, `fields`, `hints`, `files`: union; the same name with a different value is `TypeConflict`.
- `anchored_kinds`, `memory_kinds`, `shared_anchor_kinds`, `judged_kinds`: concatenated, deduplicated.
- `entry_cap`: the largest present.
- `initial_status`: the first type's.
- `verbs`: union; the same verb with a different target status is `TypeConflict{what: "verb"}`.
- `kind_statuses[k]` = the status names of the type that holds kind `k`; `kind_initial[k]` = that type's `initial_status`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn a_readme_that_names_a_type_parses_to_the_types_schema() {
    let s = parse_schema(&fm("title: Bugs\nlifetime: ledger\ntype: bug\ncommit: new-entries\n")).unwrap();
    assert_eq!(s.types, ["bug"]);
    assert_eq!(s.entry_kinds, ["bug", "friction"]);
    assert_eq!(s.initial_status, "open");
    assert!(s.required_fields.contains("severity"));
    assert_eq!(s.verbs.get("fix").map(String::as_str), Some("fixed"));
    assert_eq!(s.kind_statuses["bug"].len(), 9);
}

#[test]
fn a_ledger_of_two_types_keeps_each_kinds_statuses_and_initial() {
    let s = parse_schema(&fm("title: R\nlifetime: ledger\ntypes: [task, decision]\n")).unwrap();
    assert_eq!(s.entry_kinds, ["task", "residual", "todo", "decision"]);
    assert_eq!(s.initial_for("decision"), "accepted");
    assert_eq!(s.initial_for("residual"), "open");
    assert!(!s.kind_statuses["task"].contains("accepted"));
    assert_eq!(s.judged_kinds, ["decision"]);
}

#[test]
fn a_type_key_beside_a_type_is_refused_naming_both() {
    let errs = parse_schema(&fm("title: B\nlifetime: ledger\ntype: bug\nstatuses: {open: open}\n")).unwrap_err();
    assert!(errs.contains(&SchemaError::TypeKeyBesideType { key: "statuses".into(), types: vec!["bug".into()] }));
}

#[test]
fn an_unknown_type_is_refused_with_the_known_names() {
    let errs = parse_schema(&fm("title: B\nlifetime: ledger\ntype: bugs\n")).unwrap_err();
    assert!(errs.contains(&SchemaError::UnknownType {
        name: "bugs".into(),
        known: vec!["bug".into(), "decision".into(), "law".into(), "task".into()],
    }));
}

#[test]
fn type_and_types_together_are_refused() {
    let errs = parse_schema(&fm("title: B\nlifetime: ledger\ntype: bug\ntypes: [task]\n")).unwrap_err();
    assert!(errs.contains(&SchemaError::TypeAndTypes));
}

#[test]
fn a_legacy_readme_has_no_types_and_empty_per_kind_facts() {
    let s = parse_schema(&fm(LEDGER)).unwrap();
    assert!(s.types.is_empty() && s.kind_statuses.is_empty() && s.kind_initial.is_empty() && s.verbs.is_empty());
}

#[test]
fn every_built_in_template_that_names_no_type_parses_as_it_did() {
    // constitution, runtime, scratch, worklog: unchanged readmes, unchanged schemas.
    for t in crate::cli::boxes::templates::builtin().iter().filter(|t| !t.extra.contains_key("type")) {
        let mut extra = t.extra.clone();
        extra.insert("lifetime".into(), json!(t.lifetime.word()));
        let s = parse_schema(&Frontmatter { title: Some("T".into()), extra, ..Frontmatter::default() }).unwrap();
        assert!(s.types.is_empty(), "{}", t.name);
    }
}
```

Update the two existing assertions `SCHEMA_KEYS.len() == 27` to 29 and the index of `files` (`schema_keys_hold_files_and_collection_readme_keeps_it`, `schema_keys_has_twenty_seven_keys_and_the_write_keys_come_last`; rename the latter to `..._twenty_nine_keys_...`). If `Lifetime` has no `word()`, use the name the readme writes (`ledger`/`stream`/`scratch`) through the existing inverse of `Lifetime::from_name`. If the template test cannot reach `cli::boxes::templates` from `librarian`, move it to the tests of `src/cli/boxes/templates.rs`.

- [ ] **Step 2: Run the tests to verify they fail**

Run: `scripts/with-slot.sh cargo nextest run -p codescout --no-default-features schema::tests`
Expected: FAIL (`types` field, `KEY_TYPE`, new variants not found).

- [ ] **Step 3: Implement `expand_types`, the new fields and the `parse_schema` hook**

`parse_schema` calls `expand_types(fm)` first; on `Err` it returns those errors; on `Ok((expanded, facts))` it runs today's body on `expanded` and, when it succeeds, sets the four new fields from `facts`. `expand_types` on a readme with neither key returns the frontmatter unchanged and `None`. Add a `Display` arm for each new variant in the style of the existing ones (`<what is wrong>; <remedy>`), e.g. `type "bugs" is not a type; the types are: bug, decision, law, task`.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `scripts/with-slot.sh cargo nextest run -p codescout --no-default-features schema::tests types::tests collection::tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git commit -m "feat(box): a collection readme names its type; the schema expands it" -- src/librarian/lifecycle/schema.rs src/librarian/lifecycle/types.rs src/librarian/lifecycle/write/tests.rs src/librarian/lifecycle/entry.rs src/cli/boxes/commit.rs src/librarian/lifecycle/collection.rs src/librarian/lifecycle/refs.rs src/librarian/tracker_migration/plan/tests.rs
```
(stage each path with `git add -- <path>` first.)

