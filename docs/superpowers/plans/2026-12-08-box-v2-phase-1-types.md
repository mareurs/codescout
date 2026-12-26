---
anchors:
- src/librarian/lifecycle/schema.rs#parse_schema sha256:3644fc7a2d77d33fb734be878a80ed3b3d967e27324a28daacacf2f447ea799a
- src/cli/boxes/mod.rs#moved sha256:1b44c9d99003818843064aa48155868b5f9e43afb2c24e72856f5421aebc473b
- src/cli/boxes/run_verb.rs#run_verb_with sha256:cb172cb621039788c42f0c144f744f63c759beab5eea61b8d00a77da093125da
- src/cli/boxes/templates.rs#builtin sha256:f96f512d4a41bf654f6d33a01a49d42e73aa0dac5e1e45edc1e606819062d97d
- src/librarian/lifecycle/write.rs#apply_status sha256:5f8ab3f50bce0f87a26fbc0a87769a090c46a4cc1752ebe1715f76166d4670e5
---

# Box v2 Phase 1: entry types named once — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A collection readme may name a type (`type: bug` or `types: [task, decision]`) instead of declaring its type keys; four core types ship in the binary; each type's lifecycle and natural verbs apply per entry kind; four built-in templates become presets that name a type.

**Architecture:** Strangler fig through the one schema entry point. `parse_schema(fm)` expands `type`/`types` into the type keys a legacy readme declares today, then parses as today, so every consumer of `CollectionSchema` keeps working unchanged. Four new fields on `CollectionSchema` (`types`, `kind_statuses`, `kind_initial`, `verbs`) carry what is per type; they are empty for a legacy readme. Natural verbs are a rewrite in `moved()` (`src/cli/boxes/mod.rs`), beside `roles::apply`, into the core `close`/`edit`.

**Tech Stack:** Rust (edition of the workspace), `serde_json::Value` frontmatter maps, `include_str!` for shipped files, `cargo nextest`.

**Spec:** `docs/superpowers/specs/2026-12-08-box-v2-types-and-roles-design.md` (Phase 1 of its "Phases" section).

## Global Constraints

- IRON LAW (`CLAUDE.md`): one way per job. `box new <template> <box>/<collection>` stays the one way to make a box; no `--type` flag.
- A readme with no `type`/`types` key (a legacy readme) parses to exactly the `CollectionSchema` it gives today, with the four new fields empty.
- No entry key, `[[key]]` citation or path changes. No migration of existing readmes in this phase.
- The box read contract does not change: `box decisions --json`, `box timeline --json`, `schema_version` 1, and the test `the_read_json_of_decisions_and_timeline_carries_its_schema_version_and_pinned_keys` (`src/cli/boxes/timeline.rs`) stay green untouched.
- No natural verb may carry the name of a core verb (`add check close decisions edit end find help list now promote reaffirm show supersede timeline`, the `CORE` table in `src/cli/boxes/core.rs`).
- Agent-facing text in English, current state only (no "was", "formerly"); a behaviour change updates the prompt surfaces in the same change (`src/prompts/README.md`).
- Before completion: `./scripts/gate.sh`. Commits use explicit pathspecs (`docs/conventions/shared-checkout-commit-sequence.md`); the index is shared.

## Review Focus

1. **Every readme of this repository still parses as before.** Expected: `codescout box check` over the repository reports no finding that it did not report before the change. Pinned in Task 2 (a test that parses every built-in template readme that is not converted, unchanged) and in Task 7 (the `box check` comparison).
2. **A readme that names a type and also declares a type key** (`type: bug` plus `statuses:`). Expected: refused at parse, naming the key and the type, not silently merged. Pinned in Task 2.
3. **A natural verb typed on a legacy collection, or on a typed collection whose type lacks it** (`codescout box quality/bugs fix <entry>` before migration). Expected: no rewrite; the call takes today's path and its refusal lists the verbs. Pinned in Task 4.
4. **A status of one type set on an entry of another type in a mixed ledger** (`close <task-entry> fixed` in a `types: [bug, task]` ledger). Expected: refused, naming the kind and its allowed statuses. Pinned in Task 3.
5. **A kind alias of a type** (`--kind gotcha` in a `type: law` ledger). Expected: accepted, with the law lifecycle and initial status `new`. Pinned in Task 3.

---

## File Structure

- Create `src/librarian/lifecycle/types.rs` — `TypeDef`, the core-type registry, `TYPE_KEYS`, and `expand_types` (readme frontmatter -> expanded frontmatter + per-type facts). One responsibility: what a type is and how a readme's type names become schema keys.
- Create `src/librarian/lifecycle/types/bug.md`, `task.md`, `decision.md`, `law.md` — the four core types, frontmatter only, shipped with `include_str!`.
- Modify `src/librarian/lifecycle/schema.rs` — `KEY_TYPE`, `KEY_TYPES` in `SCHEMA_KEYS`; four new `CollectionSchema` fields; `parse_schema` calls `expand_types` first; new `SchemaError` variants; `CollectionSchema::initial_for`.
- Modify `src/librarian/lifecycle/mod.rs` — `pub mod types;`.
- Modify `src/librarian/lifecycle/entry.rs`, `src/librarian/lifecycle/write.rs` — per-kind status check.
- Modify the six `initial_status` readers (Task 3 lists them).
- Create `src/cli/boxes/natural.rs` — natural-verb rewrite. Modify `src/cli/boxes/mod.rs` (`moved`).
- Modify `src/cli/boxes/run_verb.rs` (refusal text), `src/cli/boxes/open.rs` (card line and JSON keys).
- Modify `src/cli/boxes/templates/issues/readme.md`; create `src/cli/boxes/templates/{adr,laws,residuals}/readme.md`; modify `templates::builtin()`.
- Modify the box guide source and `docs/superpowers/specs/2026-12-08-box-v2-types-and-roles-design.md` status line (Task 7).

---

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

### Task 7: Prompt surfaces, spec status, whole-repository check, gate

**Files:**
- Modify: the source of the `box` guide topic (find it: `grep -rn "box new" src/prompts src/tools/guide.rs src/cli/boxes/core.rs` and the `help` text of `new` in `src/cli/boxes/new.rs` `NEW_USAGE`), `docs/superpowers/specs/2026-12-08-box-v2-types-and-roles-design.md` (`**Status:**` line: `Phase 1 built; phases 2-5 open.`)
- Test: the prompt-surface tests that pin guide text (run the full suite)

- [ ] **Also:** in the spec's core-type table, make the natural verbs of `decision` read `accept, adopt, drop` and of `law` read `enforce, drop` (`supersede` and `reaffirm` are core verbs, kept by every type).

- [ ] **Step 2: Update the guide and `NEW_USAGE` text**

State, current situation only: a readme may name `type: <name>` (or `types: [..]`) in place of its type keys; the four core types and their natural verbs; `box new issues|adr|laws|residuals <box>/<collection>` makes a typed collection.

- [ ] **Step 3: Run the gate**

Run: `./scripts/gate.sh`
Expected: every stage passes.

- [ ] **Step 4: Compare `box check` of the base binary and the new binary over this same tree** (Review Focus 1)

Do NOT run `./scripts/rb.sh`: it would install an unmerged binary for every session on this machine. Build with `scripts/with-slot.sh cargo build --no-default-features` and run both binaries from the root of this worktree:

`<base binary> box check --json | jq -S . > before.json` and `<new binary> box check --json | jq -S . > after.json`, then `diff before.json after.json`. The base binary path is given in the dispatch.
Expected: no finding added.

- [ ] **Step 5: Commit** (pathspec: the guide file(s), `src/cli/boxes/new.rs`, the spec).

---

## Not in this plan (later phases of the spec)

- Moving consumers off the `DECISION_KIND` literal to type traits (phase 2).
- `box migrate --types`, local types in `.codescout/box/types/`, `extends`, type install from skill bundles, type `version` aliases for values (phase 3).
- Ledger-default `find`/`list`, result lines, ranking (phase 4).
- report-poc (phase 5).
