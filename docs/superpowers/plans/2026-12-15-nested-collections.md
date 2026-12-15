# Nested collections: a box holds folders of collections — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A box holds groups of collections at any depth (`docs/boxes/harness/evals/context-miner/`), addressed as `harness/evals/context-miner`, with every two-level address and path working as today.

**Architecture:** `Address` keeps `box_key` and gains a `CollectionPath` (one or more keys) in place of one collection key. Placement stays a function of the path alone: the collection of a markdown file is always its parent folder, and the first segment named `scripts`, `files` or `.hidden` marks a support folder. A group is a folder with no readme that holds collections; the CLI treats a group as it treats a box of several collections (`Aim::Box`).

**Tech Stack:** Rust (codescout CLI `codescout box`), Python (box verb scripts, one plugin script).

**Spec:** the decisions in `docs/boxes/quality/bugs/2026-12-15-a-box-cannot-hold-a-folder-of-collections-an-address-has-one.md` (§ Decisions, § Impact, § Must hold), which amend decision i of `docs/superpowers/specs/2026-11-24-box-collections-design.md` (§ "Within B, the layout").

## Global Constraints

- Work in the worktree `.worktrees/nested-collections` (branch `probe/nested-collections`). First undo the probe edit: `git -C .worktrees/nested-collections checkout -- src/librarian/lifecycle/address.rs`.
- Targeted tests: `scripts/with-slot.sh cargo test --lib -- <module path>`. Before the branch is done: `./scripts/gate.sh` once.
- Every existing two-level test stays green unchanged, except the tests that assert a refusal of a second `/` (Task 1 replaces them).
- A group folder holds no readme. A folder is a collection or a group, never both.
- A bare name matches the last segment. `x/y…` reads as `<box>/<path>` first, then as a suffix of `<box>/<path>`. Several matches name every candidate; one in the default box wins, as today.
- Any depth; no limit constant.
- `scripts` and `files` are refused as a group or collection segment (not as a box key: `docs/boxes/scripts/` is the root verbs folder).
- The readme key of a collection is the box and the path joined by `-` (`harness-evals-context-miner`). Citations stay on keys; no citation grammar change.
- Agent-facing text states the current behaviour only, with no history ("was", "formerly").
- Commit by the sequence in `docs/conventions/shared-checkout-commit-sequence.md`: `git add`, `git diff --cached`, `git commit -- <paths>` as separate calls.

## Review Focus

1. An attached file `files/<entry>/readme.md` or `files/<entry>/scripts/x.py` below a nested collection must stay an entry file, never a collection readme or a verb (Task 2 test `support_folders_decide_at_their_first_segment`).
2. A group of one collection: `codescout box harness/evals list` must act on that collection, as a box of one collection does (Task 4 test `a_group_of_one_collection_aims_at_it`).
3. A name that is a box key and also the last segment of a nested collection: the box wins, as today (Task 4 test `a_box_key_wins_over_a_nested_leaf`).
4. A `\` separator in a nested path must place as `/` does (Task 2 test `a_backslash_path_places_as_a_slash_path`).
5. `box mv harness/evals-context-miner harness/evals/context-miner` keeps the readme key, so it must not be refused as a key collision with itself, and moving the last collection out of a group leaves no empty group folder on disk (Task 5 tests).

---

### Task 1: An address with a collection path

**Files:**
- Modify: `src/librarian/lifecycle/address.rs`
- Modify: `src/librarian/lifecycle/layout.rs` (add `RESERVED_SEGMENTS`)

**Interfaces:**
- Produces, in `address.rs`:
  - `pub struct CollectionPath(Vec<Key>)`, never empty; derives `Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash`.
  - `impl CollectionPath { pub fn new(segments: Vec<Key>) -> Option<Self>` (`None` when empty)`; pub fn single(key: Key) -> Self; pub fn segments(&self) -> &[Key]; pub fn leaf(&self) -> &Key }`
  - `impl fmt::Display for CollectionPath`: segments joined by `/`.
  - `Address { pub box_key: Key, pub collection: CollectionPath }`
  - `impl Address { pub fn segments(&self) -> Vec<&Key>` (box key, then the path)`; pub fn is_within(&self, scope: &[Key]) -> bool` (true when `segments()` starts with `scope` and is longer than it)`; pub fn ends_with(&self, suffix: &[Key]) -> bool }`; `dir`, `readme_key` and `Display` unchanged in shape.
  - `parse_target(s: &str) -> Result<Target, String>`: one segment is `Bare`; two or more are `Address` with `box_key` the first and the rest the path.
- Produces, in `layout.rs`: `pub const RESERVED_SEGMENTS: [&str; 2] = [SCRIPTS_FOLDER, FILES_DIR];`

- [ ] **Step 1: Write the failing tests** (replace `parse_target_reads_an_address_and_a_bare_name` and `a_refusal_names_the_reason`; keep the rest)

```rust
#[test]
fn parse_target_reads_an_address_of_any_depth_and_a_bare_name() {
    let Ok(Target::Address(a)) = parse_target("harness/evals/context-miner") else { panic!() };
    assert_eq!(a.box_key, key("harness"));
    assert_eq!(a.collection.segments(), &[key("evals"), key("context-miner")]);
    assert_eq!(a.to_string(), "harness/evals/context-miner");
    assert_eq!(a.dir(), "docs/boxes/harness/evals/context-miner");
    assert_eq!(a.readme_key(), key("harness-evals-context-miner"));
    assert_eq!(parse_target("bugs"), Ok(Target::Bare(key("bugs"))));
    for bad in ["/b", "a/", "A/b", "", "/", "a b", "a//b", "a/B", "a/b/"] {
        assert!(parse_target(bad).is_err(), "{bad:?} must be refused");
    }
}

#[test]
fn a_reserved_segment_is_refused_below_the_box() {
    for bad in ["h/scripts", "h/files/c", "h/evals/files"] {
        let e = parse_target(bad).unwrap_err();
        assert!(e.contains("reserved"), "{bad}: {e}");
    }
}

#[test]
fn within_and_ends_with_compare_whole_segments() {
    let Ok(Target::Address(a)) = parse_target("harness/evals/context-miner") else { panic!() };
    assert!(a.is_within(&[key("harness")]));
    assert!(a.is_within(&[key("harness"), key("evals")]));
    assert!(!a.is_within(&[key("harness"), key("evals"), key("context-miner")]));
    assert!(!a.is_within(&[key("harness"), key("eval")]));
    assert!(a.ends_with(&[key("evals"), key("context-miner")]));
    assert!(!a.ends_with(&[key("miner")]));
}
```

Also add to `the_readme_key_is_the_key_of_the_readme_path` a nested address (`harness/evals/context-miner`); it fails until Task 2.

- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- librarian::lifecycle::address` — Expected: the crate does not compile (no `CollectionPath`). Expected after Task 1 code alone: the workspace still does not compile; Task 3 restores it. So run Task 1 and Task 2 tests at the end of Task 3, and keep Tasks 1–3 on the branch before any commit that must build.

- [ ] **Step 3: Implement** the interfaces above. The refusal for a reserved segment reads: `"{s:?} uses {seg:?}, a folder name reserved for a box's support files; use another name"`.

- [ ] **Step 4: Commit** together with Task 3 (the tree builds only then).

### Task 2: Placement and identity by path

**Files:**
- Modify: `src/librarian/lifecycle/layout.rs` (`place`, `entry_files_of`, `in_scripts_folder`)
- Modify: `src/librarian/identity/key.rs` (`collection_readme_parts`)
- Modify: `src/librarian/lifecycle/box_folder.rs` (`collection_addresses`)

**Interfaces:**
- Consumes: `CollectionPath`, `RESERVED_SEGMENTS` (Task 1).
- Produces: `fn support_split(below: &[String]) -> Option<(usize, &str)>` in `layout.rs`, private: the index and name of the first segment of `below` that is `scripts`, `files` or `.hidden`. `in_scripts_folder` is true when that segment is `scripts` and a segment follows it; `entry_files_of` when it is `files` or `.hidden` at index ≥ 2, with `collection_dir` = `docs/boxes/` + `below[..i]`.
- `place`: a markdown file at `below.len() >= 3` (and not a support path) belongs to the collection `below[0]` / `below[1..len-1]`; each folder segment goes through `folder_key`.
- `collection_readme_parts(parts) -> Option<(&str, Vec<&str>)>`: `[docs, boxes, box, path @ .., readme]` with a non-empty `path` that holds none of `scripts`, `files`, `.hidden` (identity cannot import lifecycle; add a test that pins these literals to `RESERVED_SEGMENTS` and `HIDDEN_DIR`). `key_of` joins box and path with `-`.
- `collection_addresses(root) -> Vec<Address>`: walks every key folder below a box at any depth, skipping `scripts`, `files` and hidden folders; a folder with a readme is a collection, and the walk still enters it (Task 6 reports a collection inside a collection). Sorted by address.
- The key space (`.codescout/key-space.toml`) and the derived index need no change of their own: neither holds a depth rule for `docs/boxes`, and both take keys from `key_of` (checked 2026-12-15). Task 7's end-to-end `find` covers them.

- [ ] **Step 1: Write the failing tests**

In `layout.rs` tests:
- `nested_entries_place_in_their_parent_folder`: `place("docs/boxes/h/evals/cm/2026-01-01-x.md")` is `Entry` of `h/evals/cm` with `collection_dir` `docs/boxes/h/evals/cm`; `place("docs/boxes/h/evals/cm/readme.md")` is `CollectionReadme`; `place("docs/boxes/quality/bugs/x.md")` unchanged.
- `support_folders_decide_at_their_first_segment`: `entry_files_of("docs/boxes/h/evals/cm/files/k/readme.md")` has `collection_dir` `docs/boxes/h/evals/cm`, `entry_key` `Some("k")`, `rest` `"readme.md"`; `in_scripts_folder("docs/boxes/h/evals/cm/files/k/scripts/x.py")` is false; `in_scripts_folder("docs/boxes/h/evals/cm/scripts/v.py")` is true; `place` of each is `None`.
- `a_backslash_path_places_as_a_slash_path`: `place("docs\\boxes\\h\\evals\\cm\\x.md") == place("docs/boxes/h/evals/cm/x.md")`.

In `key.rs` tests: `key_of("docs/boxes/h/evals/cm/readme.md")` is `h-evals-cm`; `key_of("docs/boxes/h/evals/cm/files/k/readme.md")` is not `h-evals-cm-files-k`.

In `box_folder.rs`: extend `box_keys_and_collection_addresses_list_the_folders` with `docs/boxes/harness/evals/cm/readme.md`, `docs/boxes/harness/evals/cl/readme.md` and `docs/boxes/quality/inbox/files/k/readme.md`; expect `harness/evals/cl`, `harness/evals/cm` in the list and nothing under `files`.

- [ ] **Step 2: Run** with Task 3 (see Task 1 Step 2).
- [ ] **Step 3: Implement** the interfaces above.
- [ ] **Step 4: Commit** with Task 3.

### Task 3: The consumers build and keep their behaviour

**Files:** the 27 files that `cargo check --workspace --all-targets` names once Task 1 lands (measured: 59 errors; list in the bug's § Impact).

**Interfaces:**
- Consumes: Tasks 1–2.
- Rule for each error site:
  - a construction (`collection: key(..)`): `CollectionPath::single(..)`;
  - a display or a path (`format!`, `as_str()` into text, a state folder `{STATE_DIR}/{box}/{collection}`): the `Display` of `CollectionPath` (segments joined by `/`);
  - a name compared with a bare name typed by a user: `collection.leaf()` (for example `names.rs:241`, `new.rs:965`);
  - a key that groups or identifies a collection (`judge.rs:72,99`, `timeline.rs:230,669`, `hot_view.rs:242`, `timeline/mod.rs:456`): change that field's type to `CollectionPath` or to the address `String`, never to the leaf, because two groups may hold the same leaf;
  - `new.rs:517` (`box_key == collection`, the "box and collection of one name" shorthand): true only for a one-segment path equal to the box key.

- [ ] **Step 1: Run** `scripts/with-slot.sh cargo check --workspace --all-targets --message-format short` — Expected: errors only in the listed files.
- [ ] **Step 2: Fix each site by the rule above.**
- [ ] **Step 3: Run** `scripts/with-slot.sh cargo test --lib -- librarian::lifecycle librarian::identity::key cli::boxes` — Expected: PASS, the new tests of Tasks 1–2 included.
- [ ] **Step 4: Commit** Tasks 1–3: `feat(box): an address holds a collection path of any depth`.

### Task 4: Resolution and the group as a target

**Files:**
- Modify: `src/librarian/lifecycle/collection.rs` (`resolve`)
- Modify: `src/cli/boxes/names.rs` (`target_name`, `aim`)
- Modify: `src/cli/boxes/open.rs` (`open_whole_box`), `src/cli/boxes/write.rs` (`route_add`), `src/cli/boxes/mod.rs` (the `Aim::Box` arms)

**Interfaces:**
- Consumes: `Address::is_within`, `Address::ends_with`, `CollectionPath::leaf` (Task 1).
- `resolve(root, target)`: an `Address` whose folder holds a readme resolves to itself; otherwise every collection whose `segments()` end with the typed segments; a `Bare` name matches `leaf()`, then `readme_key()`; one in `DEFAULT_BOX` wins a tie; several are `Ambiguous` with every address.
- `target_name(s)`: accepts any number of plain segments joined by `/`.
- `aim(root, target)`: when `target` is an address with no readme at its `dir()` and one or more collections `is_within` its segments, it is `Aim::Box { key: target, collections }`; one collection aims at it as a box of one does. A plain box key keeps today's rule and wins over a nested leaf.
- `route_add(root: &Path, scope: &[Key], kind: Option<&str>) -> Result<Address, Refusal>`: filters by `is_within(scope)`; refusal texts say `{scope joined by '/'}` where they said the box key.
- `open_whole_box` on a group: no "readme missing" line and no box verbs (a group has no readme and no `scripts/`).

- [ ] **Step 1: Write the failing tests** (in the `tests` modules of `names.rs` and `collection.rs`, on a tempdir with `docs/boxes/harness/evals/cm/readme.md`, `docs/boxes/harness/evals/cl/readme.md`, `docs/boxes/other/cm2/readme.md`):
  - `resolve_reads_a_nested_address_a_suffix_and_a_leaf`: `harness/evals/cm`, `evals/cm` and `cm` all resolve to `harness/evals/cm`.
  - `a_leaf_in_two_groups_is_ambiguous`: add `docs/boxes/harness/other/cm/readme.md`; `resolve("cm")` is `Ambiguous` listing `harness/evals/cm` and `harness/other/cm`.
  - `a_group_is_aimed_as_a_box`: `aim(root, "harness/evals")` is `Aim::Box { key: "harness/evals", collections: [harness/evals/cl, harness/evals/cm] }`.
  - `a_group_of_one_collection_aims_at_it`: with only `cm` in `evals`, `aim(root, "harness/evals")` is `Aim::Collection("harness/evals/cm")`.
  - `a_box_key_wins_over_a_nested_leaf`: add `docs/boxes/cm/x/readme.md` and `docs/boxes/cm/y/readme.md`; `aim(root, "cm")` is `Aim::Box { key: "cm", .. }`.
  - `add_on_a_group_routes_by_kind`: `route_add(root, &[harness, evals], Some(k))` returns the one collection of the group that declares `k`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- cli::boxes::names librarian::lifecycle::collection` — Expected: FAIL.
- [ ] **Step 3: Implement** the interfaces above.
- [ ] **Step 4: Run** the same command — Expected: PASS. Then `scripts/with-slot.sh cargo test --lib -- cli::boxes` — Expected: PASS.
- [ ] **Step 5: Commit** `feat(box): a group of collections is a target, read and routed as a box`.

### Task 5: `box new` and `box mv` into a group

**Files:**
- Modify: `src/cli/boxes/new.rs` (`address_of` and the collision check before any write)
- Modify: `src/cli/boxes/mv.rs` (`plan`, `apply`)

**Interfaces:**
- `box new <template> <box>/<group>/…/<collection>`: refuses, before writing, when another collection has the same `readme_key()`: `"{address} has the readme key {key}, which {holder} already holds; choose another name"`. Refuses when the target's parent folder is a collection (it holds a readme).
- `box mv`: the collision check ignores the source collection itself (a flat `harness/evals-cm` and a nested `harness/evals/cm` share the key `harness-evals-cm`, so the move keeps every key citation). After the move, every group folder of the source path that is empty on disk is removed. The reserved-word check runs over every segment of `to`.

- [ ] **Step 1: Write the failing tests** (in the `tests` modules of `new.rs` and `mv.rs`; use the existing fixtures of each):
  - `new_makes_a_nested_collection`: `box new <template> harness/evals/cm --title T` writes `docs/boxes/harness/evals/cm/readme.md` and no readme in `docs/boxes/harness/evals/`.
  - `new_refuses_a_readme_key_another_collection_holds`: with `harness/evals-cm` present, `box new … harness/evals/cm` refuses and names `harness/evals-cm`.
  - `new_refuses_a_collection_inside_a_collection`: with `harness/evals` a collection, `box new … harness/evals/cm` refuses.
  - `mv_moves_a_flat_collection_into_a_group`: `box mv harness/evals-cm harness/evals/cm --apply` moves the readme, the entries and `files/`; the readme key is unchanged, so no key edit is planned; the address `harness/evals-cm` in a tracked markdown file becomes `harness/evals/cm`.
  - `mv_out_of_a_group_removes_the_empty_group_folder`: after moving the only collection of `harness/evals` out, `docs/boxes/harness/evals` does not exist.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- cli::boxes::new cli::boxes::mv` — Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the same command — Expected: PASS.
- [ ] **Step 5: Commit** `feat(box): new and mv make and fill a group of collections`.

### Task 6: `box check` reports what the layout forbids

**Files:**
- Modify: `src/cli/boxes/check.rs` (`Findings`, `findings`, `render_text`)

**Interfaces:**
- Consumes: `collection_addresses` (Task 2, which lists a collection inside a collection).
- Two findings, text form:
  - `"{inner} is a collection inside the collection {outer}: move it out (codescout box mv {inner} <box>/<group>/<name>) or make {outer} a group by moving its entries"`;
  - `"{a} and {b} share the readme key {key}: rename one with codescout box mv"`.

- [ ] **Step 1: Write the failing tests** `check_reports_a_collection_inside_a_collection` and `check_reports_a_shared_readme_key` (fixtures by hand-written readmes; `box new` refuses both shapes since Task 5).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib -- cli::boxes::check` — Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** — Expected: PASS.
- [ ] **Step 5: Commit** `feat(box): check reports a collection inside a collection and a shared readme key`.

### Task 7: The surfaces outside the core, end to end

**Files:**
- Modify: `src/cli/boxes/new.rs` (the usage line `codescout box new <template> <box>/<collection>`)
- Modify: `docs/boxes/scripts/measure.py` (`grown_boxes`, line 223) and its test `docs/boxes/scripts/tests/test_measure.py`
- Modify: `docs/superpowers/specs/2026-11-24-box-collections-design.md` (§ "Within B, the layout": add an Amendments entry dated 2026-12-15 citing the bug; decision i becomes "the collection of a file is its parent folder; a group folder holds no readme")
- Separate repository, only with the operator's go-ahead: `claude-plugins/codescout-companion/skills/box-layout/layout_changes.py:37` (`COLLECTION_README` reads `docs/boxes/<box>/<path…>/readme.md`) and its test `layout-changes.test.sh`.

**Interfaces:**
- Usage line: `codescout box new <template> <box>/<collection> --title "<title>"    the same at an explicit address, and its box when it is missing; <collection> may be <group>/…/<name>, and a group folder holds no readme`.
- `grown_boxes` names a collection by the folders between `docs/boxes/` and its readme, joined by `/`.

- [ ] **Step 1: Write the failing end-to-end test** in `src/cli/boxes/` (the module that holds the CLI tempdir tests of `new`): `a_nested_collection_works_end_to_end`: `box new` two collections in `harness/evals`, `add` one entry to each, then `codescout box harness/evals list` lists both entries with their addresses, `codescout box cm show <entry>` shows the entry, and `codescout box harness find <word>` finds it.
- [ ] **Step 2: Run** it — Expected: PASS when Tasks 1–6 are right; a FAIL here names the missing piece.
- [ ] **Step 3: Update** the usage line, `measure.py` with a test for a nested readme, and the spec amendment.
- [ ] **Step 4: Run** `python3 -m pytest docs/boxes/scripts/tests/test_measure.py -q` — Expected: PASS. Then `./scripts/gate.sh` — Expected: all green.
- [ ] **Step 5: Commit** `feat(box): nested collections in the usage, measure.py and the collections spec`.
- [ ] **Step 6: Ask the operator** for the go-ahead on the `claude-plugins` change; then make it there with its own test and commit.
