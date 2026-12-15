> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 1 section after the line of dashes.

# Nested collections: a box holds folders of collections — Implementation Plan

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

