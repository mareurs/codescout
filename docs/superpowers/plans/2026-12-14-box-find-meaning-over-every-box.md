# `box find --meaning` over every box — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Steps use checkbox syntax.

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

### Task 1: `boxes_query` in `src/memory/intent/boxes.rs`

**Files:** Modify `src/memory/intent/boxes.rs` (+ its tests module).

**Interfaces:**
- Produces: `pub(crate) async fn boxes_query(door: &dyn DocDoor, keys: &[String], query: &str, limit: usize) -> Result<Value>`.
  Answer: `{"query", "boxes": <opened count>, "count", "entries": [{"box","title","status","path","id"}],
  "has_more": bool, "not_searched": [{"key","reason"}], "unparsed": [..], "unread": [..]}`, plus
  `semantic_coverage` and `hints` when the page has them. No box opened: no door call.
- `ranked_entries(door, boxes: &[BoxInfo], query, limit) -> Result<(Vec<(usize, Entry)>, bool, Value)>`
  (index into `boxes`).

- [ ] **Step 1: Write failing tests** (beside `box_query_returns_entries_of_that_box_only`, same fixture):
  `boxes_query_ranks_two_boxes_with_one_door_call` (two calls of `boxes_query` keys `notes` and a second
  box: the door sees exactly 1 call whose `filter.or` has 2 `rel_path.contains` branches; each entry
  carries its `box`), `boxes_query_lists_a_box_that_does_not_open_and_ranks_the_rest` (`not_searched[0].key`),
  `boxes_query_with_no_box_that_opens_calls_no_door`, `box_query_of_one_box_keeps_the_plain_filter`
  (filter is `{"rel_path":{"contains":…}}`, as the CLI test already asserts).
- [ ] **Step 2: Run:** `scripts/with-slot.sh cargo test --lib memory::intent::boxes::tests::boxes_query`.
  Expected: FAIL to compile or fail (no `boxes_query`).
- [ ] **Step 3: Implement.** Generalise `ranked_entries` (an item belongs to the box whose `dir` is its
  path's parent; `live` from that box's `statuses`; `item_path` from that box's `git_root`); the room
  asked is `rows_asked(limit)`. `box_query` passes a one-element slice and keeps its answer. `boxes_query`
  opens each key with `Opening::Read`, collects `not_searched`, aggregates `unparsed`/`unread`.
- [ ] **Step 4: Run** the new tests and `cargo test --lib memory::intent::boxes`. Expected: all pass.
- [ ] **Step 5: Commit** `src/memory/intent/boxes.rs`.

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

### Task 4: integrate

- [ ] **Step 1:** `./scripts/gate.sh` in the background until all exits are 0 (fast targeted tests first).
- [ ] **Step 2:** Measure with the debug binary in the main checkout: `codescout box find --meaning "<query>"`
  (expected: under 2 s, hits from several boxes) and `codescout box find --meaning "<query>" --json`.
- [ ] **Step 3:** One Opus review of the whole branch (brief loads `codescout-companion:reconnaissance`); fix Critical/Important in one pass.
- [ ] **Step 4:** Merge into `experiments` by `docs/conventions/shared-checkout-commit-sequence.md`, no push; `./scripts/rb.sh`;
  update the friction entry; post one notice.
