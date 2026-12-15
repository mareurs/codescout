> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 5 section after the line of dashes.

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

