### Task 1: Core types and the registry

**Files:**
- Create: `src/librarian/lifecycle/types.rs`, `src/librarian/lifecycle/types/{bug,task,decision,law}.md`
- Modify: `src/librarian/lifecycle/mod.rs` (add `pub mod types;`)
- Test: `src/librarian/lifecycle/types.rs` (`#[cfg(test)] mod tests`)

**Interfaces:**
- Produces:
  - `pub const TYPE_KEYS: [&str; 11]` = `entry_kinds, statuses, initial_status, fields, anchored_kinds, memory_kinds, shared_anchor_kinds, judged_kinds, entry_cap, files, hints` (each the existing `KEY_*` constant of `schema.rs`).
  - `pub struct TypeDef { pub name: String, pub version: u32, pub keys: BTreeMap<String, Value>, pub verbs: BTreeMap<String, String> }` — `keys` holds only `TYPE_KEYS`; `verbs` maps a natural verb to its target status.
  - `pub fn core_types() -> &'static [TypeDef]` (parsed once, `OnceLock`), sorted by name.
  - `pub fn core_type(name: &str) -> Option<&'static TypeDef>`.

Type file format (frontmatter only): `name`, `version`, `verbs` (map), then the type keys. Content, copied from today's readmes:

| file | entry_kinds | statuses (class) | initial | other keys | verbs |
|---|---|---|---|---|---|
| `bug.md` | bug, friction | open, taken, investigating, zombie, landed: open; fixed, mitigated, wontfix, superseded: terminal | open | `fields` exactly as `src/cli/boxes/templates/issues/readme.md` (severity enum high/med/low required; claimed_by, unverified, no_fix_commit, last_observed scalar; related list); `hints: {landed: verify, zombie: reproduce first}`; `anchored_kinds: [bug, friction]` | take: taken, fix: fixed, mitigate: mitigated, wontfix: wontfix |
| `task.md` | task, residual, todo | open, taken: open; blocked: blocked; done, dropped, superseded: terminal | open | — | take: taken, block: blocked, done: done, drop: dropped |
| `decision.md` | decision | proposed: deferred; accepted: open; adopted, superseded, dropped: terminal | accepted | `fields: {confidence: {type: enum, values: [high, med, low]}, source: {type: scalar}}` (not required); `anchored_kinds: [decision]`, `judged_kinds: [decision]` | accept: accepted, adopt: adopted, drop: dropped |
| `law.md` | law, gotcha | new: open; in-force: deferred; superseded, dropped: terminal | new | `entry_cap: 8192`; `anchored_kinds`, `judged_kinds`, `memory_kinds`: [law, gotcha] | enforce: in-force, drop: dropped |

`block` and `enforce` target a status that needs `revisit_by`: no date is invented. The existing refusal names `revisit_by`, and the caller passes it in the JSON of the same call.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn the_four_core_types_load_sorted_and_each_parses_as_a_readme_schema() {
    let names: Vec<&str> = core_types().iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["bug", "decision", "law", "task"]);
    for t in core_types() {
        // A type's keys plus a title and a lifetime are a whole legacy readme.
        let mut extra = t.keys.clone();
        extra.insert("lifetime".into(), json!("ledger"));
        let fm = Frontmatter { title: Some("T".into()), extra, ..Frontmatter::default() };
        parse_schema(&fm).unwrap_or_else(|e| panic!("{}: {e:?}", t.name));
    }
}

#[test]
fn a_natural_verb_targets_a_status_of_its_type_and_never_a_core_verb_name() {
    for t in core_types() {
        let statuses = t.keys["statuses"].as_object().unwrap();
        for (verb, status) in &t.verbs {
            assert!(statuses.contains_key(status), "{}: {verb} -> {status}", t.name);
            assert!(!crate::cli::boxes::core::is_core(verb), "{}: {verb} is a core verb", t.name);
        }
    }
}

#[test]
fn a_type_holds_only_type_keys() {
    for t in core_types() {
        assert!(t.keys.keys().all(|k| TYPE_KEYS.contains(&k.as_str())), "{}", t.name);
    }
}
```

If `crate::cli::boxes::core::is_core` is not reachable from `librarian` (layering), copy the 15 core names into the test as a literal array and add a test in `src/cli/boxes/core.rs` that asserts the literal equals the `CORE` names.

- [ ] **Step 2: Run the tests to verify they fail**

Run: `scripts/with-slot.sh cargo nextest run -p codescout --no-default-features types::tests`
Expected: FAIL (module `types` not found).

- [ ] **Step 3: Write the four type files and `types.rs`**

`core_types()` parses each embedded file with `crate::markdown::frontmatter::parse`, takes `name`, `version`, `verbs` out of `extra`, and keeps the rest as `keys`. A file that does not parse is a programming error: `expect` with the file name.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `scripts/with-slot.sh cargo nextest run -p codescout --no-default-features types::tests`
Expected: PASS (3 tests).

- [ ] **Step 5: Commit**

```bash
git add -- src/librarian/lifecycle/types.rs src/librarian/lifecycle/types/bug.md src/librarian/lifecycle/types/task.md src/librarian/lifecycle/types/decision.md src/librarian/lifecycle/types/law.md src/librarian/lifecycle/mod.rs
git commit -m "feat(box): four core entry types ship in the binary" -- src/librarian/lifecycle/types.rs src/librarian/lifecycle/types/ src/librarian/lifecycle/mod.rs
```

