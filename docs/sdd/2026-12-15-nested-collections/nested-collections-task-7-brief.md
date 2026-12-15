> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 7 section after the line of dashes.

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
