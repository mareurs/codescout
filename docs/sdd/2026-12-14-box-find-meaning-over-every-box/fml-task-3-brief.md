> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 3 section after the line of dashes.

# `box find --meaning` over every box — Implementation Plan

**Goal:** `codescout box find --meaning Q` with no key, and with the key of a box of several
collections, ranks the entries of every collection through one `doc find`.

**Architecture:** `ranked_entries` in `src/memory/intent/boxes.rs` takes a slice of boxes and builds
one `rel_path` filter (`or` for several). A new `boxes_query` answers many boxes; the one-box
`box_query` calls the same code. `src/cli/boxes/read.rs` prints the many-box answer and falls back to
a text search as the one-box path does. `src/cli/boxes/mod.rs` dispatches the key-less form to it.

**Tech Stack:** Rust, `DocDoor` (the `doc` door), `cargo test` in the worktree (`scripts/with-slot.sh`).

**Spec:** `docs/superpowers/specs/2026-12-14-box-find-meaning-over-every-box-design.md`

## Global Constraints

- All text of the repository is English. A hit line is `<box>  <entry key>  <status>  <title>`; the
  last line of a text answer is the scope. A refusal exits 2 and starts `NOT DONE —`.
- `box_query` answers `memory` MCP: its JSON keeps every field it has now.
- A test string or comment holds no lone `{` or `}` (`tests/tool_reachability.rs` counts braces).
- Commit by path: `git add -- <files> && git commit -m … -- <files>`.

## Review Focus

- A collection whose folder does not open: listed as `not_searched`, the others still ranked.
- A page full of rows from many boxes: `has_more` says more may match, as for one box.
- Two boxes with the same entry key: each hit names its box, none is dropped (dedupe is per file).
- A box key that opens one collection: unchanged answer (the existing tests pin it).
- A linked worktree: the text fallback runs over all the boxes, before any door call.

---

### Task 3: dispatch, refusals and help

**Files:** Modify `src/cli/boxes/mod.rs`, `src/cli/boxes/read.rs` (refusal text and test), the box card text that
lists `find <text>   title/body [--all|--meaning Q]` (find it with `grep "--all|--meaning Q"`), tests.

- [ ] **Step 1: Write failing tests:** `a_keyless_find_with_meaning_takes_the_async_path` (extends
  `only_a_find_with_meaning_takes_the_async_path_and_a_plain_find_does_not`),
  `a_box_of_several_collections_is_searched_by_meaning_over_each_of_them`, and update
  `find_all_takes_all_and_refuses_meaning_and_an_empty_text` to the synchronous refusal text.
- [ ] **Step 2: Run.** Expected: FAIL.
- [ ] **Step 3: Implement.** `is_meaning`: drop the `!args.root_form && args.key.is_some()` conditions for
  `find` (keep `asks_for_help`, `!is_root_command`); `meaning_run`: key-less form uses `collection_targets(root)`;
  `Aim::Box` uses its collections with `in_box = Some(key)`; `Aim::Collection` unchanged. The synchronous
  `find_all`/`find_over` refusal says: "`--meaning` asks the semantic index, which runs in `run`, not in
  `evaluate`: nothing is searched here". Update the card line and `src/main.rs` help only where they name the one-box limit.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test --lib cli::boxes`. Expected: all pass.
- [ ] **Step 5: Commit.**

