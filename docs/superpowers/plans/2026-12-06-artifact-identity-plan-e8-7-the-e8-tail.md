# E8-7: the E8 tail Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Delete the dead paths that E8-6 left behind, and replace the one parked smoke test with the two tests that its steps never had.

**Architecture:** No new surface. Each task removes code that no live path reaches, or pins behavior that no test pins. One task (T4) removes two keys from the `workspace_state_at` response. One task (T5) is gated on a check, and it may end as a comment fix only.

**Tech Stack:** Rust (`src/librarian/tools/`), `cargo nextest` through `scripts/with-slot.sh`.

**Spec:** `docs/superpowers/plans/2026-11-30-artifact-identity-plan-e8-roadmap-the-old-catalog-is-deleted.md`, section "The E8 tail (after E8-6)". Ruling E of `docs/superpowers/plans/2026-12-06-artifact-identity-plan-e8-6-the-migration-source-goes.md` put these items here.

## Global Constraints

- Work in a worktree `codescout-wt/e8-7` on branch `e8-7`, forked from `experiments`. Run cargo only as `TMPDIR=/dev/shm scripts/with-slot.sh cargo ...`.
- Run the full gate once, at integration: `TMPDIR=/dev/shm ./scripts/gate.sh`, in the background. Merge `experiments` into the branch first, and gate that tree.
- Write every repository text in English. Agent-facing text states the current situation only (`src/prompts/README.md`): no "was removed", no "formerly".
- Commit by exact paths: `git add -- <path>`, then `git diff --cached --name-only` in a separate call, then `git commit -m ... -- <paths>`. Never bypass a hook.
- Merge, push and release only on the operator's word.
- A test that pins a removed behavior is deleted. A test that pins a kept behavior is not weakened.

## Review Focus

The spec is a roadmap list. These cases are the ones it implies and no task's tests exercise by themselves:

- A `note` whose `text` is present but not a string (`{"text": 5}`) must refuse with `note.text required`, like a missing `text`. (T1)
- `event_list` with `kinds: ["bogus"]` must return an empty page, not an error. (T1)
- A `get` on a collection readme in a linked-worktree session must still build the table from the session's own checkout. (T5)
- A consumer that reads `status_from_current_row` or `scope_fallback` must not exist outside evidence files. (T4)
- A comment edit must not change the bytes of any string a test asserts on. (T6)

---

### Task 1: Pin the two behaviors the parked smoke test pinned alone

**Files:**
- Modify: `src/librarian/tools/event_create_derived_tests.rs` (add one test)
- Modify: `src/librarian/tools/timeline.rs` (add one test in its `mod tests`, next to `event_list_pages_with_truncated_and_a_hint_when_more_match`)

**Interfaces:**
- Consumes: in `event_create_derived_tests.rs`: `derived(&[(&str, &str)]) -> (TempDir, PathBuf, ToolContext)`, `event(ctx, id, event) -> anyhow::Result<Value>`, `refusal(result) -> String`, `read(path) -> String`, `NOTES`, `NOTES_TEXT`. In `timeline.rs` tests: `checkout(&[EventText]) -> (TempDir, PathBuf, ToolContext)`, `listed(ctx, args) -> Value`, `ids(&Value) -> Vec<String>`, `event(id, kind, n) -> EventText`.
- Produces: nothing later tasks use.

These two tests describe behavior that exists today (`event_create.rs` `validate_payload`, `timeline.rs` `Args.kinds`). They pass at once. Prove each one catches a mutation.

- [ ] **Step 1: Write `a_note_without_a_string_text_is_refused_and_writes_nothing`**

In `event_create_derived_tests.rs`. For each payload in `[json!({}), json!({"text": 5})]`, call `event(&ctx, "notes", json!({"kind": "note", "payload": p}))` on `derived(&[(NOTES, NOTES_TEXT)])`. Assert `refusal(..)` contains `note.text required`, and `read(&root.join(NOTES)) == NOTES_TEXT` after each call. Add the repo's `// mutation:` line above the test: "accept a note whose `text` is not a string, or write the section before the payload check."

- [ ] **Step 2: Write `event_list_kinds_keeps_only_those_kinds_newest_first`**

In `timeline.rs`. Build `checkout(&[event("p", "note", 0), event("c", "decision", 1), event("n", "note", 2)])`. Assert through `listed(&ctx, json!({"id": "notes", "kinds": K}))` and `ids(&v)`: `["note"]` gives `["n", "p"]`; `["decision"]` gives `["c"]`; `["decision", "note"]` gives `["n", "c", "p"]`; `["bogus"]` gives `[]` with `v["count"] == 0`. Add a `// mutation:` line: "ignore `kinds`, or match it as a prefix, or error on an unknown kind."

- [ ] **Step 3: Run both and see them pass**

Run: `TMPDIR=/dev/shm scripts/with-slot.sh cargo nextest run --no-default-features -E 'test(a_note_without_a_string_text_is_refused_and_writes_nothing) | test(event_list_kinds_keeps_only_those_kinds_newest_first)'`
Expected: 2 passed.

- [ ] **Step 4: Prove each test catches its mutation**

Comment out the `note.text required` check (`event_create.rs`, `validate_payload`), run the first test, expect FAIL. Restore. Make `timeline.rs` ignore `kinds` (pass `None` to the query), run the second, expect FAIL. Restore. `git diff --stat` must show only the two test files.

- [ ] **Step 5: Commit**

`test(librarian): pin note.text required and the event_list kinds filter`

---

### Task 2: Delete the parked `timemachine_full_chain`

**Files:**
- Modify: `tests/librarian/timemachine_smoke.rs`

**Interfaces:**
- Consumes: T1 (the two steps of the chain that no other test pinned are now pinned).
- Produces: a file that holds only `a_plain_document_reads_stale_after_its_review_known_wrong` and the helpers it uses.

Coverage of the 18 steps, checked 2026-12-06 (the ledger of this plan keeps the table): steps 1-5 and 7 by `event_create_derived_tests.rs:867`, `:904`, `:964` and `event_create.rs:455`; 6 and 9 by T1; 8 and 10 by `timeline.rs:240`, `:270`, `:299`; 11-12 by `state_at.rs:1127`, `:1322` and `workspace_state_at.rs:1174-1221`; 13 by `get_derived_tests.rs:476`, `:552`; 14-15 by `graph.rs:271`, `:859`; 16 by `timeline.rs:197`. Steps 17 and 18 pin the old dual-write (a `link` also writing an event, an event also writing a link); the derived path does neither, and `event_create_derived_tests.rs:155` pins the refusal of a `superseded_by` event.

- [ ] **Step 1: Re-check the table before deleting**

For each row above, open the cited test and confirm it asserts the behavior named. A row that does not hold: stop, and add the missing test in T1's style before Step 2.

- [ ] **Step 2: Delete `timemachine_full_chain` and the comment block above it** (the `// PARKED until E8` block through the closing brace of the test)

Then delete every helper and `use` that is now unused (`mk_ctx`, `ctx_over`, `create_artifact`, imports), and fix the file's module doc if it names the full chain. Keep the comment above `a_plain_document_reads_stale_after_its_review_known_wrong`: the open bug `2026-11-24-freshness-reads-a-reviewed-event-as-stale-when-the-event-is` still names it.

- [ ] **Step 3: Verify**

Run: `TMPDIR=/dev/shm scripts/with-slot.sh cargo clippy --no-default-features --tests -- -D warnings` (expect no warning) and `TMPDIR=/dev/shm scripts/with-slot.sh cargo nextest run --no-default-features -E 'test(a_plain_document_reads_stale_after_its_review_known_wrong)'` (expect 1 passed).

- [ ] **Step 4: Commit** `test(librarian): delete the parked timemachine_full_chain; its steps are pinned elsewhere`

---

### Task 3: `ReadResolution` goes

**Files:**
- Modify: `src/librarian/tools/doc_ref.rs`, `context_derived.rs`, `derived_read.rs`, `write_target.rs`, `get_derived.rs` (all under `src/librarian/tools/`)

**Interfaces:**
- Produces: `pub(crate) fn resolve_for_read(project: &CurrentProject, fresh: &Fresh, field: &str, text: &str) -> Result<ReadTarget>`; `fn read_by_reference(...) -> Result<ReadTarget>`. `ReadTarget` keeps both fields: `old_id` is live (`get_derived.rs:233`, `context_derived.rs:146`).

- [ ] **Step 1: Change the two return types, delete the enum**

Return `ReadTarget` directly from `read_by_reference` (the single arm becomes `[rel_path] => Ok(ReadTarget { .. })`). Delete `enum ReadResolution`. Rewrite the doc comment of `resolve_for_read`: it resolves the key to a document of the checkout's derived index, with no "where a read is served from".

- [ ] **Step 2: Follow the compiler**

Each caller's `let ReadResolution::Checkout(target) = x;` becomes `let target = x;`. Drop `ReadResolution` from every `use`. Test code in `doc_ref.rs` that matches `ReadResolution::Checkout(t)` takes `t` directly.

- [ ] **Step 3: Verify**

Run: `TMPDIR=/dev/shm scripts/with-slot.sh cargo nextest run --no-default-features -E 'test(doc_ref) | test(get_derived) | test(write_target) | test(context_derived)'`
Expected: all pass, the same count as before the change (record the count first). `git grep -n ReadResolution -- src` prints nothing.

- [ ] **Step 4: Commit** `refactor(librarian): resolve_for_read returns the ReadTarget; the one-variant ReadResolution goes`

---

### Task 4: The always-empty keys go

**Files:**
- Modify: `src/librarian/tools/state_at.rs` (field `seeded_from_current_row` at line 25 and its init at line 482), `src/librarian/tools/workspace_state_at.rs` (the `status_from_current_row` insert near line 288, its test near line 1227), `src/librarian/tools/context_derived_tests.rs` (lines 857, 1293), `src/librarian/tools/doctor.rs` (line 5055)

**Interfaces:**
- Produces: a `workspace_state_at` item without `status_from_current_row`. Agent-visible; the keys carried no information (IRON LAW 4, token economy). The bug `2026-11-29-scope-fallback-is-always-false-in-find-context-workspace` is closed `fixed`; its remaining assertions of absence go.

- [ ] **Step 1: Find every reader**

Run: `git grep -nE "status_from_current_row|seeded_from_current_row|scope_fallback" -- src docs/manual .codescout/system-prompt.md`. Expect hits only in the files above. A hit anywhere else (a prompt, a manual page, a guide): amend it in this commit.

- [ ] **Step 2: Delete the field, the insert and the pins**

Delete `ReplayedState.seeded_from_current_row` and its doc comment, and the `status_from_current_row` insert with its comment. Delete the test `a_derived_item_says_its_status_is_not_from_the_current_row`. Delete each `scope_fallback` absence assertion (`context_derived_tests.rs` x2, `workspace_state_at.rs` lines near 826 and 1468, `doctor.rs` line 5055); keep the rest of those tests.

- [ ] **Step 3: Verify**

Run: `TMPDIR=/dev/shm scripts/with-slot.sh cargo nextest run --no-default-features -E 'test(state_at) | test(context_derived) | test(the_applied_scope_is_echoed_in_the_response)'`
Expected: all pass. `git grep -nE "status_from_current_row|seeded_from_current_row" -- src` prints nothing.

- [ ] **Step 4: Commit** `refactor(librarian): workspace_state_at drops status_from_current_row, always false`

---

### Task 5: `get_table::load_root_and_rel_path`: prove it dead, then cut it

**Files:**
- Modify: `src/librarian/tools/get_table.rs` (lines 36-52 and 96-126), `src/librarian/tools/get.rs` (line 393)

**Interfaces:**
- Consumes: `row.abs_path` of `get::call` is `project.git_root.join(rel_path)` (`get_derived.rs:162`), and `managed_roots` lists the session's `git_root` first (`mod.rs`, doc of `root_and_rel_path`).

The function tries to find the root of an absolute path that `get` has just built from that root. Its refusal of a readme "no root holds" cannot fire from `get`. One branch needs proof: the nested-worktree narrowing in `root_and_rel_path` (`mod.rs:478-483`).

- [ ] **Step 1: Decide on evidence**

Show whether a derived document can sit under a nested worktree directory of the checkout (read `derived/build` for the directories the index skips, and test it: a checkout with `.worktrees/x/docs/boxes/b/README.md` that is gitignored or a nested checkout). Record the answer in the commit message.

- [ ] **Step 2a: If no derived document can sit there (expected)**

Change `readme_table` to `readme_table(project_root: &Path, rel_path: &str) -> Result<Option<ReadmeTable>>`. `get.rs:393` passes `&project.git_root` and `&row.rel_path`. Delete `load_root_and_rel_path`; drop `root_and_rel_path` and `unrooted_placement` from `get_table.rs` imports. Fix both doc comments ("a catalog row's `abs_path`", "the catalog's Windows spelling" go).

- [ ] **Step 2b: If one can**

Keep the code. Fix only the stale doc comments, and write the reachable case into the doc comment of `load_root_and_rel_path` as the reason it stays.

- [ ] **Step 3: Verify**

Run: `TMPDIR=/dev/shm scripts/with-slot.sh cargo nextest run --no-default-features -E 'test(get_table) | test(get_derived) | test(readme)'`
Expected: all pass, the same count as before. Add one test if none builds the table in a linked-worktree session (Review Focus): the table comes from the worktree's own entries.

- [ ] **Step 4: Commit** `refactor(librarian): readme_table takes the root and path get already holds`

---

### Task 6: Sweep the comments that name the old catalog

**Files:**
- Modify: comment lines only, in the files that `git grep -niE "old catalog|old-catalog|old_catalog" -- 'src/*.rs'` lists (131 lines on 2026-12-06, in about 60 files)

**Interfaces:**
- Produces: nothing code reads. This task is separable: the operator may drop it.

Rule: change a line only if it is a comment (`//`, `///`, `//!`) that tells history or says a thing "reads no old catalog" as if it were a live choice. Rewrite it to state the current situation, or delete it when it carries no fact. Do not touch: any string or `assert!` (`src/librarian/writers_boundary_tests.rs` holds 23 guards that the code never names the old catalog), a doc comment that names the hidden ignored flags (`src/cli/trackers.rs`), or `src/prompts/mod.rs` text (read `src/prompts/README.md` first; follow its rule for any edit there).

- [ ] **Step 1: Save the list** (`git grep -niE ... > $SCRATCH/old-catalog-before.txt`) and classify each line: comment, string, assertion.

- [ ] **Step 2: Edit the comments**

Every changed line must stay true. A comment that says "E4a-R8" as provenance stays; only the old-catalog phrase changes. Hooks print "documents that rest on <file>" for an anchored file: follow each hint in the same commit.

- [ ] **Step 3: Verify**

Run `cargo fmt --check` through `./bundled/fmt-mine.sh --check` and `TMPDIR=/dev/shm scripts/with-slot.sh cargo check --no-default-features --tests`. `git diff` must contain only comment lines: `git diff -U0 | grep '^[+-]' | grep -vE '^(\+\+\+|---)' | grep -vE '^[+-]\s*//'` prints nothing.

- [ ] **Step 4: Commit** `docs(librarian): comments state the derived index, not the old catalog`

---

### Task 7: The roadmap and the memory say what was done

**Files:**
- Modify: `docs/superpowers/plans/2026-11-30-artifact-identity-plan-e8-roadmap-the-old-catalog-is-deleted.md` (section "The E8 tail"), `.codescout/memories/artifact-identity-state.md`

- [ ] **Step 1: Roadmap**

Rewrite the section as done, per item. Say that `cross_root_cites_edges: None` was not dead: `DoctorScope::new` leaves it `None` at `Scope::All` on purpose (`doctor/scope.rs:105-110`), and `doctor.rs:846` and `:910` read it. Say that `ReadTarget.old_id` is live. State the T5 outcome.

- [ ] **Step 2: Memory**

Add the STATE line for E8-7: the branch, the commit list, the gate result, what was not dead. NEXT: the operator's list (worktree cleanup, push, machine files).

- [ ] **Step 3: Check the bug that names the removed field**

Read `docs/boxes/quality/bugs/2026-11-22-state-at-seeds-the-past-frontmatter-from-the-current-row-so.md`. If T4 is its fix, say so in the final report; the operator decides on the close.

- [ ] **Step 4: Gate and report**

Merge `experiments` into `e8-7`, run `TMPDIR=/dev/shm ./scripts/gate.sh` in the background, and report the counts. Commit by exact paths. Do not merge `e8-7` into `experiments`.
