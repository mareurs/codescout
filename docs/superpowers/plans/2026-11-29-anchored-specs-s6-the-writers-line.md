# Anchored Specs S6 (The Writer's Line) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** When a codescout write tool creates or edits a live spec or plan that has no `anchors:`, its response carries one line, once per agent and document, that teaches `codescout anchors <doc> --anchor path#symbol`.

**Architecture:** A pure predicate `lacks_anchors(root, rel_path)` in `lifecycle/anchor/document.rs` decides. `call_content` evaluates it after a successful, not held, write that names a path, and hands the result to a new engine `anchor-teach` (RetrievalKey::Path, `Corpus::DocumentAnchors`, the corpus S5's `stale-anchors` already uses). The engine stamps `anchor-teach:<doc>` in the ledger and emits one trailing block.

**Tech Stack:** Rust. `engines::{coordinator, emitters}`, `tools::core::types::call_content`, `lifecycle::anchor::document`.

**Spec:** `docs/superpowers/specs/2026-11-29-anchored-specs-design.md`, section "S6", the Constraints, and "Tests that decide it" 4.

## Global Constraints

- "One anchor format, one hash, one writer, one judge": S6 adds none of them. Liveness and scope are `read_doc_anchors(..).live` and `in_scope`.
- "Every agent-facing line states the current situation only, with no history (`src/prompts/README.md`), and each block is under 400 bytes."
- The spec's line: "this document has no anchors; anchor each symbol its mechanism rests on: codescout anchors {doc} --anchor path#symbol (or path:line)". "No line once the document has anchors."
- A production read in `src/librarian` goes through `crate::librarian::read_door::for_project(root).text(&path)`, never `std::fs`.
- Tests: `scripts/with-slot.sh cargo test --lib --no-default-features -- <filter>`. Format each touched file with `rustfmt --edition 2021 --emit stdout < f > tmp && cp tmp f` (the pre-commit hook refuses unformatted code; `./bundled/fmt-mine.sh` refuses to run while peers hold files). The full gate (`./scripts/gate.sh`) runs once, at the end. A new `const` that bounds output needs a `// cap-class: NOT_A_CAP — <reason>` line (test `every_cap_constant_is_classified`).

## Rulings (the spec leaves these to the builder)

- **R1. Once per agent and document.** The ledger key is `anchor-teach:<rel path of the document>`. A second document written later teaches again; the same document does not. Cost if wrong: an agent that writes ten specs sees ten short lines.
- **R2. Writers only.** The line comes from calls where `Tool::is_write` is true, the call names a `path`, the call succeeded, and the result is not a held write (`is_held_write`). A read of an unanchored spec gives nothing: readers are S5's business.
- **R3. "No anchors" means no `anchors:` key that reads.** A document whose `anchors:` list holds only items that do not read (`DocAnchors::unread` not empty) is not taught: it has the key, and teaching a second `--anchor` would hide the broken items.
- **R4. A new, empty spec is taught too.** `create_file` of a spec gives the line at once, although `prepare` still refuses a target whose file is uncommitted: the refusal of `codescout anchors` says so, and the line stays the spec's text.
- **R5. Own engine, shared corpus.** `anchor-teach` follows `stale-anchors` in `ENGINES`. A document that has anchors cannot also lack them, so the shared `Corpus::DocumentAnchors` never makes the two compete.

## Review Focus

1. A failed write and a held write (`pending_ack`) give no line (Task 3, `a_failed_write_and_a_held_write_teach_nothing`).
2. A read call that names an unanchored live spec gives no line (Task 3, `a_read_of_an_unanchored_spec_teaches_nothing`).
3. An ended status, a hidden folder and a file outside the two folders give no line (Task 1, `lacks_anchors_is_false_for_a_document_that_is_not_live_or_not_in_scope`).
4. A document whose only anchor items do not read is not taught (Task 1, `lacks_anchors_is_false_when_the_key_holds_items_that_do_not_read`).
5. Two documents written in turn each get the line once; the second write of the first gets none (Task 3, `each_document_is_taught_once_per_agent`).

---

### Task 1: `lacks_anchors`

**Files:**
- Modify: `src/librarian/lifecycle/anchor/document.rs` (new `pub fn lacks_anchors`; tests in the existing `tests` module)

**Interfaces:**
- Consumes: `in_scope(&str) -> bool`, `read_doc_anchors(&str) -> DocAnchors { anchors, live, unread }`, `crate::librarian::read_door::for_project(root).text(&Path) -> Result<String, ReadError>` (the S5 `doc_drift` reads the same way).
- Produces: `pub fn lacks_anchors(root: &Path, rel_path: &str) -> bool`. True only when `in_scope(rel_path)`, the file reads, the document is live, and it has no anchor and no unread anchor item. Never fails: what cannot be read gives `false`.

- [ ] **Step 1: Write the failing tests** in `document.rs`:
  - `lacks_anchors_is_true_for_a_live_spec_with_no_anchors_key`: a spec with `status: draft` and no `anchors:`; also one with no frontmatter at all; also a plan (`docs/superpowers/plans/p.md`).
  - `lacks_anchors_is_false_for_a_spec_that_has_anchors`.
  - `lacks_anchors_is_false_for_a_document_that_is_not_live_or_not_in_scope`: each of `ENDED_STATUSES`; `docs/superpowers/notes/n.md`; `docs/superpowers/plans/.buddy/p.md`; a missing file.
  - `lacks_anchors_is_false_when_the_key_holds_items_that_do_not_read`: `anchors:\n- not an anchor\n`.
- [ ] **Step 2: Run to verify RED.** `scripts/with-slot.sh cargo test --lib --no-default-features -- lacks_anchors`. Expected: compile error (`lacks_anchors` missing), then FAIL once a stub exists; the first assertion that fails is the `true` case.
- [ ] **Step 3: Implement** `pub fn lacks_anchors(root: &Path, rel_path: &str) -> bool` in `document.rs`: scope check, read through the read door (`.ok()` on error gives `false`), `read_doc_anchors`, then `doc.live && doc.anchors.is_empty() && doc.unread.is_empty()`.
- [ ] **Step 4: Run to verify GREEN.** Same command. Expected: 4 passed. Then `-- librarian::lifecycle::anchor librarian::read_door` for the guard. Expected: pass.
- [ ] **Step 5: Commit.** `git add src/librarian/lifecycle/anchor/document.rs && git commit -m "feat(anchors): lacks_anchors, the predicate of the writer's line"` (pathspec form, see Global Constraints).

---

### Task 2: The `anchor-teach` engine

**Files:**
- Modify: `src/engines/coordinator.rs` (`PostCtx` gains `pub doc_unanchored: Option<&'a str>`; the literal in its tests)
- Modify: `src/engines/emitters.rs` (`emit_anchor_teach`, `anchor_teach_text`; tests; the `ctx` test helper literal)
- Modify: `src/engines/mod.rs` (a row in `ENGINES`, `owns_anchor_teach_key`, the module table, `live_keys`, the ownership and registry-order tests)
- Modify: the other `PostCtx { .. }` literals so the crate compiles: `src/tools/core/types.rs` (`doc_unanchored: None` for now, Task 3 fills it), `src/cli/call.rs` (`attach_door_guide`), `src/tools/onboarding.rs`.

**Interfaces:**
- Consumes: `PostCtx::{doc_unanchored, anchored_path}`; `GuideLedger::{contains, insert}`; `crate::tools::guide_emit::trailing_block`.
- Produces: `pub(crate) fn emit_anchor_teach(ctx: &PostCtx<'_>, ledger: &mut GuideLedger) -> Emitted`; the engine row `id: "anchor-teach"`, `key: RetrievalKey::Path`, `corpus: Corpus::DocumentAnchors`, `mode: Mode::Push`, `owns_key` = key starts with `anchor-teach:`, placed after `stale-anchors` and before `craft-skills`.

The block text for a document `{doc}` (the trailing block adds the leading newline):

```
<!-- this document has no anchors, once per agent. Anchor each symbol its mechanism rests on: codescout anchors {doc} --anchor path#symbol (or path:line) -->
```

- [ ] **Step 1: Write the failing tests.**
  - In `emitters.rs`: `anchor_teach_is_delivered_once_per_document` (exact text above for `docs/superpowers/specs/s.md`; the ledger holds `anchor-teach:docs/superpowers/specs/s.md`; a second call is `Declined`; a call for another document emits again); `anchor_teach_declines_without_a_document`; `anchor_teach_stays_within_four_hundred_bytes_for_a_long_path` (a 200-byte path; the block with its leading newline is at most 400 bytes); `anchor_teach_never_sets_a_hint`.
  - In `engines/mod.rs`: extend `registry_order_is_delivery_precedence` (the ids gain `"anchor-teach"` after `"stale-anchors"`; `take(6)` wired, `ENGINES[6].emit_post.is_none()`), and the key-space tests with `anchor-teach:docs/superpowers/specs/s.md` (owned by `anchor-teach` only, and `stale-anchors:` and `anchored:` keys are not).
- [ ] **Step 2: Run to verify RED.** `scripts/with-slot.sh cargo test --lib --no-default-features -- engines::`. Expected: compile errors (the field and the function are missing), then FAIL.
- [ ] **Step 3: Implement** the field (doc comment: the spec or plan the call wrote that has no anchors, judged by `call_content` before the ledger lock, `None` otherwise), the emitter, the engine row and the key predicate, and update the module table and the `Corpus::DocumentAnchors` comment in `engines/mod.rs`. Fix every `PostCtx` literal. `emit_anchor_teach` never sets a hint.
- [ ] **Step 4: Run to verify GREEN.** Same command. Expected: all `engines::` tests pass.
- [ ] **Step 5: Commit.** Pathspec commit of the files above, message `feat(anchors): the anchor-teach engine, the writer's line`.

---

### Task 3: Wire `call_content`, end to end, the spec as built

**Files:**
- Modify: `src/tools/core/types.rs` (`call_content`: capture the write flag before `self.call`; compute `doc_unanchored` beside `doc_drift`)
- Modify: `src/tools/core/tests.rs` (tests beside the `anchored-entries` end-to-end tests)
- Modify: `docs/superpowers/specs/2026-11-29-anchored-specs-design.md` (section S6 as built)

**Interfaces:**
- Consumes: Task 1's `lacks_anchors`; Task 2's `PostCtx::doc_unanchored`; in `call_content`: `self.is_write(&input)`, `anchored_path`, `anchor_root`, `is_held_write(&val)`.
- Produces: the pinned behaviour. Capture `let is_write_call = self.is_write(&input);` before `self.call` consumes `input`. After the call succeeds, `doc_unanchored = Some(rel)` only when `is_write_call`, the result is not a held write, `anchored_path` is `Some(rel)`, and `lacks_anchors(&root, &rel)` on the blocking pool (same pattern as `doc_drift`). Pass `doc_unanchored: doc_unanchored.as_deref()` in the `PostCtx` literal.

- [ ] **Step 1: Write the failing tests.** A test tool `DocWriteTool { mode }` (modes: ok, fail, held `{"pending_ack": "x"}`; `is_write` true, reads `path`) and the existing `PathTool` for reads. `rooted_ctx(&root)` and a project with the live spec `docs/superpowers/specs/s.md` without anchors (and a second spec `t.md`).
  - `a_write_of_an_unanchored_spec_teaches_once`: the first call's text holds the block of Task 2 for `s.md`; the same call again does not.
  - `each_document_is_taught_once_per_agent`: `s.md`, then `t.md` (taught), then `s.md` again (not).
  - `a_read_of_an_unanchored_spec_teaches_nothing`: `PathTool` naming `s.md`.
  - `a_failed_write_and_a_held_write_teach_nothing`: and the next successful write does teach (the control).
  - `a_write_of_an_anchored_or_archived_spec_teaches_nothing`: `s.md` with `anchors:` and one with `status: archived` (spec test 4).
  - `a_write_outside_the_two_folders_teaches_nothing`: `src/a.rs`, and `docs/superpowers/notes/n.md`.
- [ ] **Step 2: Run to verify RED.** `scripts/with-slot.sh cargo test --lib --no-default-features -- tools::core::tests::a_write_of_an_unanchored tools::core::tests::each_document_is_taught tools::core::tests::a_read_of_an_unanchored tools::core::tests::a_failed_write tools::core::tests::a_write_of_an_anchored tools::core::tests::a_write_outside`. Expected: the first two FAIL (no block); the four "teaches nothing" tests pass already, which is why each carries a positive control in the same test.
- [ ] **Step 3: Implement** the capture and the lookup in `call_content`, and pass the field.
- [ ] **Step 4: Run to verify GREEN.** Same command, then `-- engines:: librarian::lifecycle::anchor tools::core::tests::a_read_of_an_anchored`. Expected: pass.
- [ ] **Step 5: Real data.** After a build, edit (for example `edit_file` on a scratch copy outside the specs folders does not count: use a spec in `docs/superpowers/specs/` that lacks anchors, found with `git grep -L '^anchors:' -- docs/superpowers/specs`) and read the response. Expected: the line, once. Record the block and its byte count in the commit message. Revert the edit.
- [ ] **Step 6: Update the spec.** In section S6, state the line as built: the block text of Task 2, the trigger (a successful write that names the document), the ledger key, and the shape (R1-R3). State the current situation only. Keep one fact in one place.
- [ ] **Step 7: Run the gate once.** `./scripts/gate.sh` in the background with the wake hook. Expected: green. Report any red test by name.
- [ ] **Step 8: Commit.** Pathspec commit, message `feat(anchors): a write of an unanchored spec teaches codescout anchors; S6 as built`.

---

## Self-review

- **Spec coverage.** Trigger "creates or edits a live S1 document that has no anchors": Tasks 1 and 3. Line text and `--anchor path#symbol (or path:line)`: Task 2. "Once per agent": R1, Task 2. "No line once the document has anchors": Tasks 1 and 3. Test 4 (archived: no line): Tasks 1 and 3. Under 400 bytes: Task 2.
- **Type consistency.** `lacks_anchors`, `doc_unanchored`, `emit_anchor_teach`, `anchor-teach:` are the same names in every task.
- **Not verified when written.** Whether `create_file` and `edit_file` results carry `pending_ack` only on held writes (`is_held_write` says so); whether a librarian `doc` write carries a `path` (if not, it gives no line, which is a gap, not a failure). The effect on agents is the spec's measurement, not this plan's.
