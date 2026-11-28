# The File Contract Gate on Every Route (MCP gap) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A status write that breaks the `files:` contract of a readme is refused on every route: the CLI, the MCP tool `memory(box=...)`, and `promote`. It is refused in one place.

**Architecture:** The contract evaluation and the hash-file code move from `src/cli/boxes/` to `src/librarian/lifecycle/` (`file_contract.rs`, `hashes.rs`), because the test `memory_intent_imports_nothing_from_the_cli` (`src/memory/intent/boxes.rs`) forbids `memory` from importing `cli`. The gate then runs inside the three functions of `src/memory/intent/boxes.rs` that put an entry in a status: `box_set`, `box_close_with` and `file_entry_in`. The CLI keeps an early call of the same pure gate, so a refusal still comes before `.gitignore` changes.

**Tech Stack:** Rust; no new dependency.

**Spec:** `docs/superpowers/specs/2026-11-27-self-contained-box-design.md`, "The file contract". Part 2 plan: `docs/superpowers/plans/2026-11-28-self-contained-box-part-2-the-file-contract.md`. Open items: residual `2026-11-28-file-contract-part-2-merged-14b04e19a-what-is-open-and-the` (`codescout box runtime/residuals`).

## Global Constraints

- Behaviour of the CLI does not change. Every test of part 2 (`boxes::`, `lifecycle::`, `tests/cli_box.rs`) stays green with no edit except the one named in Task 2.
- `src/memory/` imports nothing from `crate::cli::` (the guard test stays and passes).
- `librarian::lifecycle` imports nothing from `crate::memory::`, `crate::cli::` or `crate::tools::` (checked at `d97eef558`+: it imports none of them today). The one new edge is `crate::librarian::current_project::linked_checkout`, a sibling module inside `librarian`.
- A gate refusal is a `ContractRefusal { pub reason: String, pub hint: Option<String> }`, a plain type of `file_contract.rs`, as `lifecycle` keeps one error type per module (`AnchorError`, `EntryError`, `CollectionLoadError`). `RecoverableError` lives in `src/tools/core/` and `lifecycle` must not name it. `src/memory/intent/boxes.rs` maps it with `refuse(reason, hint)`; the CLI maps it to a `Refusal` with the same reason and hint.
- The gate asks only when the status moves: a write that keeps the status is `check`'s to judge (as in part 2).
- The MCP route cannot attach files. Its `planned` list is always empty.
- Out of scope, filed in the residual: `supersede` (`src/memory/intent/decisions.rs`, closes `decision` entries as `superseded`), a raw `codescout call doc update`, and a hand edit. `check` reports them.
- Commit trailer `Co-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>`. No `--no-verify`. No push.

## Review Focus

- `promote` of an entry whose kind has a contract that binds `promoted`: the source stays open, with its status and body byte identical, and the refusal names the missing file.
- An MCP `memory(action="edit", status=...)` on an entry that already holds every required file: it passes. The gate must not refuse a legal move because MCP has no `--attach`.
- A hidden file that the hash file lists and this clone does not hold: the MCP route refuses with the same line as the CLI, and in a linked worktree it names the main checkout.
- A CLI `edit --status X --attach f` where `f` is the missing file: it passes at the early call and at the seam (the seam receives the same `planned` list). A seam that ignored `planned` would refuse it.
- A move into a status the contract does not bind, and a `title` or `fields` change with no status: no gate call, no read of the entry folder.

---

### Task 1: Move the contract code below the CLI (no behaviour change)

**Files:**
- Create: `src/librarian/lifecycle/file_contract.rs`, `src/librarian/lifecycle/hashes.rs`
- Modify: `src/librarian/lifecycle/mod.rs` (add `pub mod file_contract; pub mod hashes;`), `src/cli/boxes/contract.rs` (shrinks to `planned_files` and re-exports), `src/cli/boxes/hashes.rs` (becomes `pub(super) use crate::librarian::lifecycle::hashes::*;` or is deleted with its imports repointed), `src/cli/boxes/files.rs`, `src/cli/boxes/write.rs`, `src/cli/boxes/write/rewrite.rs`, `src/cli/boxes/mod.rs`
- Test: the moved tests go with their code; the suite is the evidence.

**Interfaces:**
- Produces, all `pub` in `librarian::lifecycle::file_contract`:
  - `struct PlannedFile { pub name: String, pub hidden: bool, pub bytes: Vec<u8> }`
  - `struct Verdict { pub problems: Vec<String>, pub absent_hidden: Vec<String> }`
  - `fn evaluate(root: &Path, box_key: &str, collection_dir: &str, entry_key: Option<&str>, contract: &FileContract, planned: &[PlannedFile]) -> Verdict`
  - `fn binds(contract: &FileContract, status: &str) -> bool`
  - `fn hashed_names<'a>(schema: &'a CollectionSchema, kind: &str) -> &'a [String]`
  - `fn hash_file_rel(collection_dir: &str, entry_key: &str) -> String`
  - `fn read_hash_file(root: &Path, rel: &str) -> Result<String, String>` (the error is the reason; the hint of the CLI wrapper stays in `cli::boxes::files`)
  - `struct ContractRefusal { pub reason: String, pub hint: Option<String> }`
  - `struct StatusWrite<'a> { pub box_key: &'a str, pub verb: &'a str, pub dir: &'a str, pub entry: &'a str, pub entry_key: Option<&'a str>, pub kind: &'a str, pub status: &'a str }`
  - `fn gate_status(root: &Path, schema: &CollectionSchema, w: &StatusWrite<'_>, planned: &[PlannedFile]) -> Result<(), ContractRefusal>`
- `src/cli/boxes/contract.rs` keeps `planned_files(sources: &[PathBuf], hidden: bool) -> Vec<PlannedFile>` and a `gate(...)` wrapper that maps `ContractRefusal` to `Refusal`.

- [ ] **Step 1: Move `hashes.rs` unchanged** to `lifecycle/hashes.rs` (visibility `pub`). Repoint the `use super::hashes` lines. Run `scripts/with-slot.sh cargo test --lib hashes::` and expect the same count as before.
- [ ] **Step 2: Move `evaluate`, `Verdict`, `PlannedFile`, `binds`, `hashed_names`, `attach_remedy`, `hash_problems`, `schema_problems`, `file_ref`, `at` and their tests** to `file_contract.rs`. `read_hash_file` and `hash_file_rel` move with them; the `Refusal` of `read_hash_file` becomes a `String` reason, and `cli::boxes::files::read_hash_file` wraps it back into the `Refusal` with its `rm --` hint.
- [ ] **Step 3: Move `gate_status` and `StatusWrite`.** The `linked_worktree(root)` call becomes `crate::librarian::current_project::linked_checkout(root)`, which returns `(checkout, main)`; the line that names the main checkout reads that `main`. The `Refusal` return becomes `ContractRefusal`.
- [ ] **Step 4: Repoint the two CLI call sites** (`write.rs` `file()`, `rewrite.rs` `rewrite`) to `cli::boxes::contract::gate`, which returns `Result<(), Refusal>`.
- [ ] **Step 5: Verify.** Run `scripts/with-slot.sh cargo test --lib boxes:: lifecycle::` and `scripts/with-slot.sh cargo test --test cli_box`. Expected: same pass counts as at `14b04e19a` (1775 and 332), including `memory_intent_imports_nothing_from_the_cli`. Run `grep -rn "crate::memory\|crate::cli\|crate::tools" src/librarian/lifecycle/file_contract.rs src/librarian/lifecycle/hashes.rs`; expected: no output.
- [ ] **Step 6: Commit** `refactor(box): the file contract evaluation moves below the CLI`.

### Task 2: Gate `box_set` and `box_close_with`

**Files:**
- Modify: `src/memory/intent/boxes.rs` (`BoxInfo`, `Entry`, `open_box`, `box_set`, `box_close`, `box_close_with`), `src/tools/memory/intent.rs` (two call sites), `src/cli/boxes/write/rewrite.rs`, `src/cli/boxes/promote.rs:794`, `src/cli/boxes/door.rs` (one test call)
- Test: `src/memory/intent/boxes.rs` tests; `src/cli/boxes/write/rewrite.rs` tests (flip one)

**Interfaces:**
- Consumes: Task 1's `gate_status`, `StatusWrite`, `PlannedFile`.
- Produces: `box_set(door, box_key, subject, title, fields, status, planned: &[PlannedFile])`, `box_close_with(door, box_key, subject, status, content, planned: &[PlannedFile])`; `box_close` keeps its signature and passes `&[]`. `BoxInfo` gains `schema: CollectionSchema` (a clone) and `collection_dir: String` (repo-relative, the `loaded.dir`). `Entry` gains `kind: String` from `row.node.meta.entry_kind`.

- [ ] **Step 1: Write the failing tests** in `boxes.rs`, on a box whose readme declares `files:` for kind `case` with `statuses: [labelled]`, `required: [scan.pdf]`:
  - `box_set_into_a_bound_status_without_the_file_is_refused_and_writes_nothing`: the answer is an error naming `scan.pdf` and `edit <key> --attach scan.pdf`; the entry bytes are as before.
  - `box_set_into_a_bound_status_with_the_file_held_passes`.
  - `box_close_into_a_bound_terminal_status_without_the_file_is_refused` (the contract lists `done`).
  - `box_set_that_keeps_the_status_or_changes_a_field_does_not_read_the_entry_folder` (the folder is missing; the call passes).
  - `a_hash_line_whose_hidden_file_is_not_on_this_clone_refuses_with_the_clone_line`.
  - `box_set_in_a_linked_worktree_names_the_main_checkout` (use the existing linked-worktree fixture of `rewrite.rs` tests).
- [ ] **Step 2: Run them** (`scripts/with-slot.sh cargo test --lib box_set_into box_close_into`). Expected: FAIL (no gate).
- [ ] **Step 3: Implement.** In `box_set`, after `find_entry` and the existing status checks, when `status` is `Some(s)` and `s != entry.status`, call `gate_status(door.root(), &bx.schema, &StatusWrite { box_key, verb: "edit", dir: &bx.collection_dir, entry: &key, entry_key: Some(&key), kind: &entry.kind, status: s }, planned)` and return its error as `refuse(r.reason, r.hint.unwrap_or_default())`. Do the same in `box_close_with` with `verb: "close"`, after the `already_closed` check and before `rewrite`. `key` is the file stem of `entry.path`, as `box_set` already computes it.
- [ ] **Step 4: Thread `planned`.** The CLI `rewrite` passes `planned_files(&rw.attach, rw.hidden)` to both; `intent.rs`, `promote.rs` and `box_close` pass `&[]`. Keep the early `gate` call in `rewrite.rs` unchanged.
- [ ] **Step 5: Flip the pinned gap.** `the_mcp_route_is_not_gated_in_this_part` (`rewrite.rs`) becomes `the_mcp_route_is_gated_like_the_cli`: the same `box_set` call now returns an error, and the file keeps `status: open`. Delete its scope comment.
- [ ] **Step 6: Add the CLI and `promote` tests.** `edit_status_with_the_attach_that_supplies_the_file_passes_at_the_seam` (in `rewrite.rs`). In `promote.rs`: `promote_into_a_status_the_contract_binds_is_refused_and_leaves_the_source_byte_identical`.
- [ ] **Step 7: Run** `scripts/with-slot.sh cargo test --lib boxes:: lifecycle::` and `--test cli_box`. Expected: all pass. Mutation probe (`./scripts/mutation-probe.sh` or by hand): remove the gate call in `box_close_with`; the `promote` test and the close test must fail.
- [ ] **Step 8: Commit** `feat(box): the file contract gates box_set and box_close_with, so MCP and promote are gated`.

### Task 3: Gate `add` in `file_entry_in`

**Files:**
- Modify: `src/memory/intent/boxes.rs` (`AddContext`, `file_entry_in`), `src/cli/boxes/write.rs` (`file()` passes its `planned`)
- Test: `src/memory/intent/boxes.rs`, `src/cli/boxes/write.rs`

**Interfaces:**
- Consumes: Task 1 and 2 types.
- Produces: `AddContext` gains `planned: &'a [PlannedFile]` (default empty). The gate runs before `doc(create)`, with `entry_key: None`, `entry` = the quoted title, `status` = `entry.status` or the schema's `initial_status`, `verb: "add"`.

- [ ] **Step 1: Tests.** `box_add_of_a_kind_whose_contract_binds_the_initial_status_is_refused` (the refusal says `add \`--attach scan.pdf\` to this call`, and no file is created). `box_add_of_a_kind_without_a_contract_is_unchanged`. In `write.rs`: `add_with_the_attach_that_supplies_the_file_passes_at_the_seam`.
- [ ] **Step 2: Run, expect FAIL.**
- [ ] **Step 3: Implement** the gate in `file_entry_in` after the duplicate checks and before `create`. The kind is the entry's kind (or the box's one kind, as `file_entry_in` already resolves it).
- [ ] **Step 4: Run** `boxes::` and `cli_box`; expect all pass.
- [ ] **Step 5: Commit** `feat(box): the file contract gates add on every route`.

### Task 4: Close out

**Files:**
- Modify: `.codescout/harness.md` (the `files:` block: gate scope sentence), `src/cli/boxes/check.rs` or `contract` doc comments that say "MCP route is not gated", the residual entry
- Test: `tests/cli_box.rs`

- [ ] **Step 1: Real-binary test** `the_real_binary_refuses_a_set_through_the_mcp_door_function`: not possible through the CLI alone; instead extend `the_real_binary_refuses_a_labelled_edit_through_a_verb_script` with a `promote` into a bound status. Expected: exit 2, `NOT DONE`.
- [ ] **Step 2: Docs.** `grep -rn "not gated\|MCP route\|left to .check" src docs/conventions .codescout/harness.md` and replace each claim with the current rule: every route is gated; `supersede`, a raw `doc update` and a hand edit are `check`'s.
- [ ] **Step 3: Residual.** Close the item "MCP route and `promote` gate gap" with the merge SHA. File `supersede` as a new residual entry.
- [ ] **Step 4: Gate.** `./scripts/gate.sh` once at integration, in the worktree's leased `target/`.
- [ ] **Step 5: Commit** `docs(box): every route is gated by the file contract`.
