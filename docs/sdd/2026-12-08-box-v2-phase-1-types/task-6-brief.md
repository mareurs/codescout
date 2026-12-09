### Task 6: Four built-in templates become presets that name a type

**Files:**
- Modify: `src/cli/boxes/templates/issues/readme.md` (frontmatter: `version: 4`, `type: bug`, keep `lifetime`, `singleton`, `summary`, `key_style`, `commit`, `rank`, `sink`, `hot_cap`, `stale_after`; remove `entry_kinds`, `statuses`, `initial_status`, `fields`, `hints`; body unchanged)
- Create: `src/cli/boxes/templates/adr/readme.md` (`type: decision`, `lifetime: ledger`, `commit: new-entries`, `hot_cap: 12`, summary `decisions about the system, with their alternatives and what they cost`, body: the "What goes in / How an entry lives" text of `docs/boxes/knowledge/adr/readme.md` cut to under 2000 bytes), `src/cli/boxes/templates/laws/readme.md` (`type: law`, `key_style: name`, `commit: new-entries`, `hot_cap: 12`, body from `docs/boxes/knowledge/laws/readme.md` cut likewise), `src/cli/boxes/templates/residuals/readme.md` (`type: task`, `lifetime: ledger`, `commit: new-entries`, `hot_cap: 12`, summary `work that a finished step or plan leaves undone`)
- Modify: `src/cli/boxes/templates.rs` (`builtin()`: alphabetical `adr, constitution, issues, laws, residuals, runtime, scratch, worklog`), its tests that compare the built-in list
- Test: `src/cli/boxes/templates.rs` tests, `src/cli/boxes/new.rs` tests

**Interfaces:**
- Consumes: `KEY_TYPE` in `SCHEMA_KEYS` (Task 2), so `templates::parse` and `collection_readme` accept `type`.
- Produces: `box new issues <box>/<collection>` writes a readme whose frontmatter holds `type: bug` and no `statuses`.

A repository folder `.codescout/box/templates/<name>` still replaces a built-in of the same name (`templates::load`), so this repository's own `adr` template keeps winning here.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn box_new_issues_writes_a_readme_that_names_the_bug_type() {
    let r = empty_repo();
    make(&["new", "issues", "bugs/bugs", "--title", "Bugs"], r.path()).unwrap();
    let readme = std::fs::read_to_string(r.path().join("docs/boxes/bugs/bugs/readme.md")).unwrap();
    assert!(readme.contains("\ntype: bug\n"), "{readme}");
    assert!(!readme.contains("\nstatuses:"), "{readme}");
}

#[test]
fn the_built_in_presets_are_listed_in_name_order() {
    let names: Vec<_> = builtin().into_iter().map(|t| t.name).collect();
    assert_eq!(names, ["adr", "constitution", "issues", "laws", "residuals", "runtime", "scratch", "worklog"]);
}

#[test]
fn every_preset_that_names_a_type_holds_no_type_key() {
    for t in builtin().iter().filter(|t| t.extra.contains_key("type")) {
        assert!(t.extra.keys().all(|k| !TYPE_KEYS.contains(&k.as_str())), "{}", t.name);
    }
}
```

`empty_repo` and `make` follow the fixtures of `src/cli/boxes/new.rs` tests.

- [ ] **Step 2: Run to verify they fail**

Run: `scripts/with-slot.sh cargo nextest run -p codescout --no-default-features cli::boxes::templates cli::boxes::new`
Expected: FAIL.

- [ ] **Step 3: Rewrite `issues`, add the three presets, extend `builtin()`**

- [ ] **Step 4: Run to verify they pass**

Run: same command. Expected: PASS.

- [ ] **Step 5: Commit** (pathspec: the four readmes and `src/cli/boxes/templates.rs`).

