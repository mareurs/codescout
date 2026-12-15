> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 4 section after the line of dashes.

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

