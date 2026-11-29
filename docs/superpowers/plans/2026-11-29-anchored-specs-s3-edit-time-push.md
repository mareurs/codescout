# Anchored Specs S3 (Edit-Time Push) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A codescout tool call that names a file pushes the live specs and plans anchored at that file, once per agent, beside the box entries it already pushes.

**Architecture:** `anchored_at` (`src/librarian/lifecycle/anchored.rs`) gains a second source: the live documents under `docs/superpowers/specs` and `plans`, read through `read_doc_anchors` and cached under one fingerprint with the box files. `AnchoredEntry` carries the document path. `emit_anchored_entries` writes the documents as their own trailing block under the ledger key `anchored:<doc path>`. No new judge and no hashing: S5's `doc_drift` still owns "changed or gone"; S3 only says which document rests on the file.

**Tech Stack:** Rust. `lifecycle::anchor::document` (`in_scope`, `read_doc_anchors`), `librarian::read_door`, `engines::emitters`.

**Spec:** `docs/superpowers/specs/2026-11-29-anchored-specs-design.md`, section "S3 — Edit time", tests 4 and 7, and the Constraints section.

## Global Constraints

- One anchor format, one hash, one judge (`anchor_reasons` / `anchor_list_reasons`): S3 adds no hash and no second liveness rule. Liveness is `DocAnchors::live`.
- "No catalog dependency: the index reads files, as `anchored_at` does today."
- "Every agent-facing line states the current situation only, with no history (`src/prompts/README.md`), and each block is under 400 bytes."
- "The once-per-agent ledger key is `anchored:<rel path of the document>`."
- Scope of a document: `in_scope(rel)` (a `.md` under `docs/superpowers/specs` or `plans`, no path component starting with `.`).
- A production read in `src/librarian` goes through `crate::librarian::read_door::for_project(root).text(&path)`, never `std::fs` (the guard test `librarian::read_door::tests::no_librarian_production_read_bypasses_the_read_door` fails otherwise). The stat walk uses `std::fs::read_dir` and `metadata`, as `stat_markdown` does.
- Tests: `scripts/with-slot.sh cargo test --lib --no-default-features -- <filter>`. The full gate (`./scripts/gate.sh`) runs once, at the end.

## Rulings (the spec leaves these to the builder)

- **R1. Own block.** Documents arrive as a second trailing block of the same engine, `anchored-entries`, not inside the box block. Reason: the 400-byte limit then binds the new text alone; the box block (about 560 bytes with three long titles today) is not touched.
- **R2. The documents block is bounded by bytes, not by count.** It lists as many documents as fit within `DOCS_BLOCK_MAX` (400 bytes, leading newline included), at least one. The block asks for an amendment and carries no re-hash command: the push comes before the commit, when `codescout anchors <doc> --reaffirm` would hash the old body, and the re-hash belongs to the reader (S5). A document not shown is not stamped and arrives on the next call that names the file. The title is cut to `DOCS_TITLE_MAX` (50 bytes).
- **R3. Fingerprint.** Documents get their own stat walk (`stat_documents`) that does not descend into a folder whose name starts with `.`. `stat_markdown` (box folders) is unchanged, so a box fingerprint cannot miss a file the box loader reads.
- **R4. Order.** The index sorts box entries first, by `(box_key, key)`, then documents by path.
- **R5. Title.** Frontmatter `title`, else the first `# ` line of the body, else the file stem. 149 specs have no frontmatter and cannot carry anchors, so the fallbacks matter only for a frontmatter that has no `title`.

## Review Focus

1. A live document in `docs/superpowers/plans/.buddy/` or `.claude/` that holds an `anchors:` list is never pushed (Task 1, `a_document_in_a_hidden_folder_is_not_found`).
2. A document with an ended `status` (archived, done, complete, shipped, superseded, validated) is never pushed (Task 1, `an_ended_document_is_not_found`; spec test 4).
3. A document with no frontmatter, a frontmatter that does not parse, or an `anchors:` item that does not read adds nothing and stops no other document (Task 1, `an_unreadable_document_contributes_nothing_and_the_rest_is_found`).
4. Many documents anchored at one file: the block stays within 400 bytes, shows at least one, stamps only what it shows, and the next call shows the rest (Task 2, `a_crowd_of_documents_stays_within_the_block_and_drains`).
5. A file anchored by both a box entry and a document gives both, in two blocks, and a second call gives neither (Task 2 and Task 3).

---

### Task 1: Index the live documents in `anchored_at`

**Files:**
- Modify: `src/librarian/lifecycle/anchored.rs` (struct `AnchoredEntry`, `anchored_at`, `fingerprint`, `build`; new `stat_documents`, `build_documents`, `document_title`; tests)
- Modify: `src/engines/emitters.rs` (test helper `anchored(n)`: add the new field to its literal)

**Interfaces:**
- Consumes: `lifecycle::anchor::document::{in_scope, read_doc_anchors, DocAnchors}` (`read_doc_anchors(&str) -> DocAnchors`, fields `anchors: Vec<Anchor>`, `live: bool`); `crate::librarian::frontmatter::parse(&str) -> Result<(Option<Frontmatter>, &str)>`; `Anchor::target.path() -> &str`; `crate::librarian::read_door::for_project(root).text(&Path)`.
- Produces: `AnchoredEntry` gains `pub doc: Option<String>` (the document's repo-relative path, `/`-separated; `None` for a box entry). For a document, `box_key` and `key` are empty strings. Add `impl AnchoredEntry { pub fn document(path: &str, title: &str) -> Self }` and `pub fn is_document(&self) -> bool`. `anchored_at(root, rel_path)` keeps its signature and now returns box entries, then documents.

- [ ] **Step 1: Write the failing tests** in the `tests` module of `anchored.rs`, beside the box tests. Add helpers `doc_text(status, title, anchors: &[&str]) -> String` (frontmatter with `status:`, an optional `title:` line, and `anchors:` items `- <target> sha256:<HASH>`, then `# Spec`) and `doc_found(path, title) -> AnchoredEntry` (= `AnchoredEntry::document`). `SPEC = "docs/superpowers/specs/s.md"`.
  - `a_live_spec_anchored_at_the_file_is_found`: a spec anchored at `src/a.rs#f` and `src/b.rs`, title `Lifetimes`: `anchored_at(root, "src/a.rs") == [doc_found(SPEC, "Lifetimes")]`, and `"src/c.rs"` gives `[]`.
  - `a_plan_is_found_too`: the same under `docs/superpowers/plans/p.md`.
  - `an_ended_document_is_not_found`: for each of `ENDED_STATUSES`, a document at `src/a.rs` is not found; a live control document at `src/b.rs` is (spec test 4).
  - `a_document_in_a_hidden_folder_is_not_found`: `docs/superpowers/plans/.buddy/x/p.md` and `docs/superpowers/specs/.claude/q.md` anchored at `src/a.rs` give `[]`; a control at `src/b.rs` is found.
  - `a_file_outside_the_two_folders_is_not_found`: `docs/superpowers/notes/n.md` and `docs/superpowers/specs/s.txt` give `[]`; a control is found.
  - `an_unreadable_document_contributes_nothing_and_the_rest_is_found`: one document with no frontmatter, one with `---\nanchors: [not closed\n---\n`, one whose anchor item is `not an anchor`, plus a good one: only the good one is found.
  - `the_title_falls_back_to_the_first_heading_then_the_stem`: no `title:` gives the `# ` line; no `title:` and no heading gives `s` (the stem of `s.md`).
  - `box_entries_come_before_documents`: a box entry and a document anchored at `src/a.rs` give `[found("notes/notes","e1"), doc_found(SPEC, "T")]`.
  - `a_changed_document_is_seen_on_the_next_call`: anchored at `src/a.rs`, rewritten to anchor `src/b.rs`: the next call gives `[]` at `src/a.rs`.
  - `a_crlf_document_is_found`: `doc_text(...)` with `\n` replaced by `\r\n`.
- [ ] **Step 2: Run to verify RED.** `scripts/with-slot.sh cargo test --lib --no-default-features -- librarian::lifecycle::anchored`. Expected: compile errors (`doc` field and `document` missing), then, once the struct compiles, FAIL on every new test.
- [ ] **Step 3: Implement.**
  - `AnchoredEntry`: add `doc`, `document`, `is_document` as above. Update the two literals (`build`, the test helper `found`) and the `anchored(n)` helper in `src/engines/emitters.rs` with `doc: None`.
  - `fn stat_documents(root: &Path, out: &mut Vec<(String, u128, u64)>)`: walk `DOC_ROOTS`; do not descend into a directory whose name starts with `.`; push `(rel, mtime_nanos, len)` for each file with `in_scope(&rel)`. Same tuple as `stat_markdown`.
  - `fingerprint(root, boxes)`: also call `stat_documents`, so one hash covers both.
  - `fn build_documents(root: &Path, index: &mut Index)`: for each in-scope file (the same walk, collecting paths), read it through the read door (`.ok()` on error: the file contributes nothing), skip when the text holds no `anchors:` (cheap prefilter), run `read_doc_anchors`, skip when `!live` or `anchors` is empty, and push `AnchoredEntry::document(path, document_title(text, path))` under `anchor.target.path()` of each anchor, once per file per document.
  - `fn document_title(text: &str, rel: &str) -> String` per ruling R5.
  - `build`: after the box loop and before the sort, call `build_documents`. Replace the final sort by one that orders box entries by `(box_key, key)` first and documents by path after (R4): sort key `(is_document, box_key, key, doc)`.
- [ ] **Step 4: Run to verify GREEN.** Same command. Expected: the new tests and the six existing `anchored_at` tests pass. Then run `-- librarian::read_door` (the guard test) and `-- engines::` (the helper change). Expected: pass.
- [ ] **Step 5: Measure the cost.** `scripts/with-slot.sh cargo test --release --lib --no-default-features -- measure_anchored_at_on_this_repository --ignored --nocapture`. Add the count of document files stat'ed to its printout (`stat_documents`). Expected: it prints a warm call under 5 ms; record the cold and warm numbers in the commit message. If the warm call is far above that, stop and report it: the spec says the fingerprint is stat only.
- [ ] **Step 6: Commit.**

```bash
git add src/librarian/lifecycle/anchored.rs src/engines/emitters.rs
git commit -m "feat(anchors): anchored_at also indexes the live specs and plans"
```

---

### Task 2: Push the documents in their own block

**Files:**
- Modify: `src/engines/emitters.rs` (`emit_anchored_entries`; new `DOCS_BLOCK_MAX`, `DOCS_TITLE_MAX`, `documents_block_text`; tests)
- Modify: `src/engines/mod.rs` (the module table row for `anchored-entries`: key `anchored:<box>/<collection>/<key>` and `anchored:<doc path>`; the `Corpus::BoxEntries` doc comment names the documents; a test)

**Interfaces:**
- Consumes: Task 1's `AnchoredEntry::{doc, is_document}`; `PostCtx::{anchored, anchored_path}`; `cut_to(s, max)` (private, same file); `crate::tools::guide_emit::trailing_block`.
- Produces: the behaviour of `emit_anchored_entries`: box entries (those with `doc == None`) give the same block as before, byte for byte; documents give a second block. Constants `pub(crate) const DOCS_BLOCK_MAX: usize = 400;` and `const DOCS_TITLE_MAX: usize = 50;`.

The documents block text, for `path` and a list of `(doc, title)`:

```
\n<!-- documents that rest on {path}, once per agent. If your change alters what one states, amend it in the same commit -->
- {doc}: {title}
```

- [ ] **Step 1: Write the failing tests** in the `anchored-entries` tests of `emitters.rs`. Add `documents(n)` (n entries `AnchoredEntry::document("docs/superpowers/specs/dNN.md", "Spec NN")`) and `all_text(e: Emitted) -> Vec<String>` (the text of every block; the existing `anchored_text` asserts one block and stays for box-only tests).
  - `a_document_arrives_in_its_own_block_after_the_box_block`: entries `anchored(1)` then `documents(1)`; two blocks; the first equals today's box block for one entry; the second equals the template above with `path = src/a.rs`; the ledger holds `anchored:laws/e01` and `anchored:docs/superpowers/specs/d01.md`.
  - `a_document_is_shown_once_per_ledger`: a second call with the same entries is `Declined`; a second call with a new document shows only the new one.
  - `only_documents_give_one_block_and_no_box_block`: `documents(1)` alone gives exactly one block, which starts `\n<!-- documents that rest on`.
  - `a_crowd_of_documents_stays_within_the_block_and_drains`: `documents(8)` with 60-byte titles. The block is at most `DOCS_BLOCK_MAX` bytes, names `d01`, ends with `+k more arrive on the next call that names this file` when some are left, and the ledger stamps only the shown ones. Repeating the call drains the rest; the call after the last one is `Declined`.
  - `a_long_title_is_cut`: a 200-byte title appears as at most `DOCS_TITLE_MAX` bytes ending in `…`.
  - `a_document_whose_path_alone_exceeds_the_block_keeps_its_whole_path_and_loses_its_title`: one document whose path is 300 bytes gives a block that holds the whole path, with the title cut away (a cut path names no file). That one line may exceed `DOCS_BLOCK_MAX`; the test asserts the whole path and no title.
  - `two_documents_with_long_titles_arrive_in_one_block`: two documents with 50-byte titles under a 26-byte path give ONE block of at most `DOCS_BLOCK_MAX` bytes that names both (the header is about 110 bytes, a line about 81 bytes plus the title). Six files in this repository already carry two anchoring documents.
  - In `engines/mod.rs`: `the_anchored_engine_owns_a_document_key`: `owners_of("anchored:docs/superpowers/specs/s.md")` is `["anchored-entries"]`, in the style of the existing `engines_over_different_corpora_own_disjoint_key_spaces`.
- [ ] **Step 2: Run to verify RED.** `scripts/with-slot.sh cargo test --lib --no-default-features -- engines::emitters engines::tests`. Expected: the new emitter tests FAIL (a document is today stamped as `anchored:/` and shown as a box line); the ownership test already passes because the prefix is `anchored:` (it pins the key space, it is not a RED test).
- [ ] **Step 3: Implement** `emit_anchored_entries`. Split `ctx.anchored` into box entries and documents. The box path is the existing code, unchanged, over the box entries. The document path: drop the documents whose key `anchored:{doc}` is in the ledger; if none remain and no box block was made, `Declined`; build the text by taking documents in order while the text stays within `DOCS_BLOCK_MAX` (at least one, with its line cut by `cut_to` if it alone does not fit), append `+{k} more arrive on the next call that names this file` when documents are left (counted inside the limit), stamp only the shown. Return both blocks in one `Emission`, box block first. The function's doc comment states the current behaviour only. Update the `engines/mod.rs` table row and the `Corpus::BoxEntries` comment.
- [ ] **Step 4: Run to verify GREEN.** Same command. Expected: the new tests pass and the existing `anchored_entries_are_delivered_once_per_ledger`, `five_anchored_entries_give_three_lines_then_two` and `twenty_anchored_entries_drain_three_at_a_time` still pass unchanged.
- [ ] **Step 5: Commit.**

```bash
git add src/engines/emitters.rs src/engines/mod.rs
git commit -m "feat(anchors): the anchored-entries engine pushes the documents anchored at a file"
```

---

### Task 3: End to end, on this repository, and the spec as built

**Files:**
- Modify: `src/tools/core/tests.rs` (tests beside the `anchored-entries` e2e tests, using `PathTool`, `rooted_ctx`, `path_call`)
- Modify: `docs/superpowers/specs/2026-11-29-anchored-specs-design.md` (section S3 states the block as built; the S5 session did the same for S5 in `d82007130`)

**Interfaces:**
- Consumes: Tasks 1 and 2; the helpers `PathTool`, `path_call`, `rooted_ctx`, `write_anchored_box` (it writes `src/a.rs` and a box `notes`).
- Produces: the pinned behaviour of `call_content` for documents. `call_content` itself does not change: it already looks `anchored_at` up for the named path.

- [ ] **Step 1: Write the failing tests** (they pass only if Tasks 1 and 2 are wired through `call_content`; run them first to see they exercise it).
  - `a_read_of_a_file_a_spec_is_anchored_at_carries_the_document_line` (spec test 7): a project with `src/a.rs` and a live spec `docs/superpowers/specs/s.md` (frontmatter `title: Lifetimes`, `anchors:` item `src/a.rs#a sha256:<64 c>`). `path_call(&tool, &ctx, "src/a.rs")` contains `<!-- documents that rest on src/a.rs, once per agent.` and `- docs/superpowers/specs/s.md: Lifetimes`; the second call by the same ledger does not.
  - `an_archived_spec_is_not_pushed` (spec test 4): the same with `status: archived`: the text holds no `documents that rest on`.
  - `a_box_entry_and_a_spec_at_one_file_give_two_blocks`: `anchored_project()` plus the spec; the first call holds `box entries anchored at src/a.rs` before `documents that rest on src/a.rs`; the second holds neither.
  - `a_call_that_names_the_spec_itself_gets_no_document_line`: `path_call(.., "docs/superpowers/specs/s.md")` holds no `documents that rest on` (the spec anchors `src/a.rs`, not itself).
- [ ] **Step 2: Run.** `scripts/with-slot.sh cargo test --lib --no-default-features -- tools::core::tests::a_read_of_a_file_a_spec tools::core::tests::an_archived_spec tools::core::tests::a_box_entry_and_a_spec tools::core::tests::a_call_that_names_the_spec`. Expected: PASS. If one fails, the wiring has a gap: use systematic-debugging, and fix `call_content` only if the cause is there.
- [ ] **Step 3: Check on real data.** `git grep -l '^anchors:' -- docs/superpowers/specs docs/superpowers/plans` lists the anchored documents. Build (`./scripts/rb.sh` per the repo rule, or `cargo build` in a leased slot), then in a codescout session call `read_file` on `src/cli/boxes/templates.rs`. Expected: a block that names `docs/superpowers/specs/2026-11-21-box-lifetimes-templates-promotion-design.md`. Record the block text and its byte count in the commit message. Pick one more anchored file from `git grep -h -A3 '^anchors:' docs/superpowers/specs` and repeat.
- [ ] **Step 4: Update the spec.** In section S3, replace "`AnchoredEntry` gains the document's path when it is not a box entry, and the push block says …" with the block as built (the exact text of the template in Task 2, the two blocks, the byte cap, the title rule). State the current situation only, with no history. Keep one fact in one place: do not repeat the S5 text.
- [ ] **Step 5: Run the gate once.** `./scripts/gate.sh` (background, with the wake hook). Expected: green. Report any red test by name, whether or not this work caused it.
- [ ] **Step 6: Commit.**

```bash
git add src/tools/core/tests.rs docs/superpowers/specs/2026-11-29-anchored-specs-design.md
git commit -m "test(anchors): a call that names a file pushes the specs anchored at it; S3 as built"
```

---

## Self-review

- **Spec coverage.** Index the live documents and skip hidden folders: Task 1. `AnchoredEntry` gains the path: Task 1. The block that names the documents that rest on {path}, with their titles, and asks for an amendment (the re-hash is S5's): Task 2. Key `anchored:<doc path>`: Task 2. Test 4 (archived: no push): Tasks 1 and 3. Test 7 (a call naming `templates.rs` pushes the spec): Task 3, plus the real-data step. Test 8 (box entry unchanged): Task 2 keeps the box block byte for byte. Constraint "under 400 bytes": R1, R2. "No catalog dependency": the index reads files.
- **Type consistency.** `AnchoredEntry::{document, is_document, doc}`, `DOCS_BLOCK_MAX`, `DOCS_TITLE_MAX`, `stat_documents`, `build_documents`, `document_title` are the same names in every task.
- **Not in this plan.** S6 (the writer's line). A judge for "changed": S5 owns it. The hidden-folder rule for box folders (R3).
- **Not verified when written.** The warm cost of the stat walk over every spec and plan file (Task 1, Step 5 measures it). Whether `Emission` allows a vector of two blocks with `..Default::default()` (it holds `blocks: Vec<…>`; `emit_stale_anchors` and the box block build one each).
