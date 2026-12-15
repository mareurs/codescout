> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 2 section after the line of dashes.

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

