> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 3 section after the line of dashes.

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

