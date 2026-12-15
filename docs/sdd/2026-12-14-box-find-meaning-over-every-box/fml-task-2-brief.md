> **From the plan header.** Its Global Constraints bind this task. The
> rest is context for the whole plan, not work for this task: your
> requirements are the Task 2 section after the line of dashes.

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

### Task 2: `find_many_by_meaning` in `src/cli/boxes/read.rs`

**Files:** Modify `src/cli/boxes/read.rs` (+ tests).

**Interfaces:**
- Consumes: `boxes_query`, `meaning_args`, `worktree_meaning_note`, `find_over`, `longest_word`, `with_notes`.
- Produces: `pub async fn find_many_by_meaning(root: &Path, targets: Vec<(String, Address)>, in_box: Option<&str>, args: &[String], json: bool) -> Result<Outcome>`
  and `pub async fn find_many_through(door: &dyn DocDoor, targets: &[(String, Address)], in_box: Option<&str>, opts: &MeaningArgs, notes: Vec<String>, json: bool) -> Result<Outcome>`.

- [ ] **Step 1: Write failing tests** (with a `ManyDoor` like `RankedDoor`, rows in two boxes):
  `find_many_meaning_prints_box_key_status_title_and_a_scope_line` (exact stdout, one door call, the
  `or` filter), `find_many_meaning_json_hits_name_their_box`, `find_many_meaning_without_an_embedder_searches_the_text_of_every_box_and_says_so`
  (note lines as the one-box test), `find_many_meaning_in_a_linked_worktree_searches_text_before_any_door_call`
  (PanicDoor), `find_many_meaning_names_a_box_that_did_not_open`, `find_many_meaning_says_more_may_match`.
- [ ] **Step 2: Run** the tests. Expected: FAIL (no function).
- [ ] **Step 3: Implement.** Display name of a hit = the `target` name whose address string equals the
  answer's box key. Scope: `semantic index of <n> boxes`, `closed entries included`, `archived entries
  not searched`, `<k> boxes not searched: <names>`, `more entries may match than the <limit> shown: raise --limit, or ask a narrower query`.
  Text line: `<h> entries ranked for "<q>" (<scope>)`. Fallback: `find_over(root, targets, in_box, [longest word], json)` with the notes.
- [ ] **Step 4: Run** the tests. Expected: PASS.
- [ ] **Step 5: Commit** `src/cli/boxes/read.rs`.

