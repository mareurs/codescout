---
id: '95e853cb856ae8c0'
kind: plan
status: draft
title: 'Memory by intent, step 1: the Rust core and the thin `memory` tool (implementation plan)'
tags:
- memory
- tool-surface
- boxes
- cap-14
topic: memory intent core
---

# Memory by intent, step 1: the Rust core and the thin `memory` tool — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** An agent adds, edits, drops one section of a memory topic, and adds, edits, sets the `## Now` of, and closes one box entry, with one `memory` call each, without resending the rest.

**Architecture:** Pure markdown functions (`src/memory/intent/text.rs`) compute the new text. A topic change runs read-modify-write inside one `WriteTransaction` lease with a section-scoped anchor merge. A box change goes through the registered `doc` tool, called in-process, so the librarian's own validation, worktree guard and key check apply. The `memory` tool parses input and dispatches; step 2 (CLI verbs) is out of scope.

**Tech Stack:** Rust, `serde_json`, `tokio`, the existing `crate::tools::Tool` trait, `cargo nextest`.

**Spec:** `docs/superpowers/specs/2026-11-19-memory-intent-core-design.md` (id `85c4ac55430ef267`, committed `1fa3f722f`). Read it first; this plan argues from it.

## Global Constraints

- `tool_surface_under_budget` (`src/server.rs`) stays green: the `memory` row of `tool_surface_report_lengths` is at most **2206** characters in total (today 185 description + 2021 schema).
- `memory` is `ActionContract::Inventory` (`src/server.rs:4135`): its `description()` and `long_docs()` name every action of the schema enum.
- Every topic write goes through `src/memory/guarded.rs`. No caller writes a topic file and its sidecar by itself.
- Agent-facing prompt text states the current situation only, with no history (`CLAUDE.md` § Prompt Surface Consistency); bump `ONBOARDING_VERSION` only as `src/prompts/README.md` says.
- Every `RecoverableError` carries a corrective hint (`docs/PROGRESSIVE_DISCOVERABILITY.md` Pattern 5). A negative result names its scope (`docs/trackers/ledgers/adr/2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays.md`, mechanism 3: on the error itself).
- Work in a worktree (`superpowers:using-git-worktrees`); the main checkout is shared. Before the branch is done: `./scripts/gate.sh`.
- Targeted test runs: `scripts/with-slot.sh cargo nextest run --workspace --no-default-features -E 'test(<name>)'`.

## Decisions this plan makes (the spec left them to the builder)

- **Parameter names.** `topic` and `content` keep their names (they have about 148 mentions in code, prompts and fixtures, and 5 in the companion plugin, counted by a peer review). A new `box` parameter names the box route. So the spec's `where` is `topic` or `box`, and the spec's `text` is `content`. Exception 1 becomes: neither or both of `topic` and `box`.
- **The `doc` handle lives on `Agent`, not on `Memory`.** `Memory` stays `pub struct Memory;`. `Agent` gets `box_doc: Arc<std::sync::OnceLock<Arc<dyn crate::tools::Tool>>>`, with `set_box_doc(&self, Arc<dyn Tool>)` and `box_doc(&self) -> Option<Arc<dyn Tool>>`. A test that never sets the slot sees the librarian runtime as absent (Review Focus 5).
- **Unadvertised, still callable.** `remember`, `recall`, `forget` and `refresh_anchors` leave the schema enum but stay dispatched and stay in `is_write`. `src/tools/semantic/index.rs:1331` tells the agent to drop orphan points with `memory(action='forget')`, and that remedy must keep working. `refresh_anchors` is the same code as `reviewed`.
- **`close` text** goes into a section `## Closed` of the entry (replaced if present). The entry's frontmatter `log` already keeps the status history.
- **A box entry body is edited in Rust, written whole.** `now`, `edit` and `close` read the entry with `doc(get, full=true)`, compute the new body with the same `text.rs` functions as topics, and write it with `doc(update, patch={body})`, under the write lock that the server holds for the `memory` call.
- **Insert at a position, rename a heading, edit the preamble** stay with `edit_file` (YAGNI). They are not ordinary changes in the measured window.

## Recon findings (2026-11-19, read in code; they correct the spec's architecture section)

1. `perform_section_edit_ext` (`src/tools/markdown/edit_markdown.rs:400`) has no `old_string`. The scoped swap is `perform_scoped_edit` (`:1121`, `pub(crate)`), which refuses a non-unique match (`:1026-1047`).
2. `Memory` is a unit struct registered at `src/server.rs:409`. The librarian tools are built later, at `:440-449`, from a `LibToolContext` that `Memory` cannot reach. So the box route uses the registered `doc` adapter (`Arc<dyn crate::tools::Tool>`), kept in a slot on `Agent` (`ToolContext.agent`) that `src/server.rs` fills after `:449`. The slot is not a field of `Memory`: `Memory` is built as a bare unit struct at about 150 sites (`src/tools/memory/tests.rs` 140, `tests/integration.rs`, `src/tools/core/tests.rs`, `src/tools/config/tests.rs`), and `Agent` is built at 7 sites in `src/agent/mod.rs` only.
3. The cross-process write lock is taken by the server for a call whose `is_write` is true (`src/server.rs:1978`), not by the adapter. A nested `doc` adapter call from inside `memory` takes no second lock.
4. `update_anchors_on_write` (`src/memory/anchors.rs:367`) skips the write when the merged list is empty, so a stale sidecar survives a write that removes every cited path.
5. `merge_anchors` (`:158`) re-hashes every carried-over anchor, so a whole-topic merge marks every section reviewed.
6. Re-embedding (`cross_embed_memory`, `src/tools/memory/mod.rs:284`) needs the MCP `ToolContext` and already reports failure in `warnings` (`mod.rs:1206-1243`).

## Review Focus

1. Two `add` calls to one topic at the same time: both facts land (no lost update). Test in Task 3.
2. A `subject` that matches two headings, or a heading one level deeper than the topic's section level: refused, naming both lines. Test in Task 1.
3. A topic file with `\r\n` line endings: `edit` still finds a single match. Test in Task 1.
4. A topic held only by the main checkout, seen from a linked worktree: `add` refuses and names the main checkout; no shadow copy appears. Test in Task 5.
5. The librarian runtime did not start (no `doc` tool registered): every box action refuses with that reason, and every topic action still works. Test in Task 5.

---

### Task 1: Pure section functions

**Files:**
- Create: `src/memory/intent/mod.rs`, `src/memory/intent/text.rs`
- Modify: `src/memory/mod.rs` (add `pub mod intent;`)
- Test: `src/memory/intent/text.rs` (`#[cfg(test)] mod tests`)

**Interfaces:**
- Produces (all `pub(crate)`, all `anyhow::Result<SectionChange>`):
  - `struct SectionChange { pub content: String, pub old_section: String, pub new_section: String }` — `old_section` / `new_section` are the matched section's text before and after (empty when it did not exist / was removed); Task 2 reads them.
  - `append_to_section(doc: &str, subject: &str, text: &str)` — appends `text` as a new paragraph at the end of the section `subject`; when no such section exists, appends `\n## {subject}\n\n{text}\n` at the end of `doc`.
  - `replace_section(doc: &str, subject: &str, text: &str)` — replaces the body of `subject` (heading kept), or appends it as `append_to_section` does.
  - `edit_in_section(doc: &str, subject: &str, old_string: &str, new_string: &str)` — wraps `perform_scoped_edit(doc, subject, old_string, new_string, false)`.
  - `drop_section(doc: &str, subject: &str)` — wraps `perform_section_edit_ext(doc, subject, "remove", None, None, false)`; a missing section is an error.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn append_to_one_of_ten_sections_leaves_the_other_nine_byte_identical() // build 10 `## S{i}` sections, append to S5, assert every other section's text is unchanged byte for byte
#[test] fn append_to_a_missing_section_adds_it_at_the_end()
#[test] fn replace_section_keeps_the_heading_and_swaps_the_body()
#[test] fn edit_in_section_refuses_an_old_string_that_occurs_twice() // error text names the count
#[test] fn edit_in_section_refuses_an_absent_old_string()
#[test] fn edit_in_section_matches_across_crlf_line_endings()
#[test] fn a_subject_matching_two_headings_is_refused_naming_both_lines()
#[test] fn drop_section_of_a_missing_subject_is_an_error()
#[test] fn section_change_reports_old_and_new_section_text()
```

- [ ] **Step 2: Run them, expect FAIL** (`cannot find function append_to_section`).
  Run: `scripts/with-slot.sh cargo nextest run --workspace --no-default-features -E 'test(memory::intent::text)'`
- [ ] **Step 3: Implement the five functions in `text.rs`.** Locate a section through the same `HeadingQuery` the edit engine uses, so ambiguity and fuzzy-match rules are the engine's own. `subject` given without `#` matches the topic's section level (the shallowest level below the title, as `apply_sections_filter` defines it).
- [ ] **Step 4: Run them, expect PASS.**
- [ ] **Step 5: Commit** — `git add src/memory/intent src/memory/mod.rs`, `git diff --cached --name-only`, `git commit -m "feat(memory): pure section functions for intent verbs (CAP-14)" -- src/memory/intent src/memory/mod.rs`

### Task 2: Section-scoped anchor merge

**Files:**
- Modify: `src/memory/anchors.rs`
- Test: `src/memory/anchors.rs` (`mod tests`)

**Interfaces:**
- Consumes: `SectionChange` (Task 1).
- Produces: `pub fn update_anchors_on_section_write(project_root: &Path, memories_dir: &Path, topic: &str, change: &SectionChange) -> Result<()>`

Algorithm (not determined by the signature):

```text
old_cited = extract_paths(change.old_section); new_cited = extract_paths(change.new_section)
topic_cited = extract_paths(change.content)
for each existing anchor a (skip machine_local):
  a.path in new_cited            -> re-hash
  a.path in old_cited, not in topic_cited -> prune (its last citation left)
  otherwise                      -> keep a.hash unchanged
for each p in new_cited not yet kept -> add with a fresh hash (as seed_anchors does)
empty result -> remove the sidecar file; else write it
```

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn a_section_write_keeps_the_hash_of_an_anchor_cited_only_by_another_section()
#[test] fn a_section_write_rehashes_an_anchor_its_new_section_cites()
#[test] fn a_section_write_adds_a_new_path_cited_by_its_new_section()
#[test] fn a_drop_prunes_an_anchor_whose_only_citation_left()
#[test] fn a_drop_keeps_an_anchor_another_section_still_cites()
#[test] fn a_write_that_leaves_no_anchor_removes_the_sidecar()
```

- [ ] **Step 2: Run, expect FAIL.** `-E 'test(memory::anchors::tests::a_)'`
- [ ] **Step 3: Implement `update_anchors_on_section_write`** with the algorithm above.
- [ ] **Step 4: Run, expect PASS.**
- [ ] **Step 5: Commit** `src/memory/anchors.rs` — `"feat(memory): section-scoped anchor merge; a drop prunes its orphans (CAP-14)"`.

### Task 3: Guarded write, section mode

**Files:**
- Modify: `src/memory/guarded.rs`
- Create: `src/memory/intent/topic.rs`
- Test: `src/memory/guarded.rs` and `src/memory/intent/topic.rs`

**Interfaces:**
- Consumes: Task 1 functions, Task 2 `update_anchors_on_section_write`, `WriteTransaction::begin` / `existing()` / `write()` (`src/memory/write_transaction.rs:22-142`).
- Produces:
  - `pub fn guarded_section_write(store: &MemoryStore, anchor_root: Option<&Path>, topic: &str, edit: impl FnOnce(&str) -> anyhow::Result<SectionChange>) -> Result<(SectionChange, Vec<String>), GuardedWriteError>` — begins the transaction, refuses a missing topic (`GuardedWriteError::Failed` with a `RecoverableError` "topic `{topic}` does not exist in {dir}; create it with memory(action=\"write\")"), calls `edit` on `existing()` **under the same lease**, writes, then runs the section anchor merge. No shrink check.
  - In `topic.rs`: `pub(crate) enum TopicVerb<'a> { Add { subject: &'a str, content: &'a str }, Edit { subject: &'a str, old_string: &'a str, new_string: &'a str }, Drop { subject: &'a str } }` and `pub(crate) fn apply(store: &MemoryStore, anchor_root: Option<&Path>, topic: &str, verb: TopicVerb) -> Result<(SectionChange, Vec<String>), GuardedWriteError>`.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn section_write_reads_and_writes_under_one_lease()          // two threads, each Add a different subject to one topic; both sections present after join
#[test] fn section_write_skips_the_shrink_guard_for_a_large_drop()   // drop a section that is 80% of the topic -> Ok
#[test] fn section_write_on_a_missing_topic_names_write()
#[test] fn section_write_in_the_private_store_writes_no_sidecar()    // anchor_root = None
#[test] fn whole_topic_write_still_refuses_a_shrink_over_half()       // existing guarded_write unchanged
```

- [ ] **Step 2: Run, expect FAIL.**
- [ ] **Step 3: Implement `guarded_section_write` and `topic::apply`.** `guarded_write` keeps its signature; both functions share one private helper for the transaction and the anchor step, so neither path can drop the anchor step.
- [ ] **Step 4: Run, expect PASS**, plus the existing `memory::guarded` tests.
- [ ] **Step 5: Commit** — `"feat(memory): section-mode guarded write, read-modify-write under one lease (CAP-14)"`.

### Task 4: Box route through the `doc` tool

**Files:**
- Create: `src/memory/intent/boxes.rs`
- Test: `src/memory/intent/boxes.rs` (build the `doc` adapter the way `src/librarian/adapter.rs:1853-1867` builds one for tests, over a tempdir collection with `entry_kinds`, `statuses` and one `open` entry)

**Interfaces:**
- Consumes: Task 1 functions; an `Arc<dyn crate::tools::Tool>` whose `name()` is `"doc"`; `crate::tools::ToolContext`.
- Produces (`pub(crate) async fn`, each returns `anyhow::Result<serde_json::Value>`):
  - `box_add(doc: &dyn Tool, ctx: &ToolContext, box_key: &str, kind: &str, subject: &str, content: &str, fields: Option<&Value>)` — refuses a live entry with the same normalised title (lowercase, punctuation removed, whitespace collapsed, the rule of `.codescout/scripts/residuals/add.py:normalise`), naming that entry's path; else `doc(create, collection=box_key, kind, title=subject, body=content, extra=fields)`. The answer carries `"committed": false` and a hint naming `codescout box {box_key} add` as the committing route.
  - `box_edit(doc, ctx, box_key, subject, old_string, new_string)`, `box_now(doc, ctx, box_key, subject, content)`, `box_close(doc, ctx, box_key, subject, status, content)` — find the one live entry whose normalised title equals `subject` (no match: error listing up to 5 nearest live titles and the box key; two: error naming both paths), `doc(get, full=true)`, compute the new body with `edit_in_section` / `replace_section("Now")` / `replace_section("Closed")`, then `doc(update, patch={body}, status=…)` (status only for close).
  - `box_list(doc, ctx, box_key)` and `box_query(doc, ctx, box_key, query, limit)` — `doc(find, filter={rel_path prefix box dir})` and `doc(find, semantic=query)` filtered to the box dir. A zero names the box key and its directory.
- The box directory is the parent of the readme that `doc(get, id=box_key)` returns. Live entries are the rows `doc(find)` returns by default, excluding `readme.md`, `index.md`, `statistics.md` (as `add.py` does).
- A `kind`, field or status the readme does not declare is refused by `doc` itself; `boxes.rs` passes that refusal through unchanged (exception 4).

- [ ] **Step 1: Write the failing tests**

```rust
#[tokio::test] async fn box_add_creates_an_entry_and_says_it_is_not_committed()
#[tokio::test] async fn box_add_refuses_a_live_entry_with_the_same_normalised_title()
#[tokio::test] async fn box_add_with_an_undeclared_kind_lists_the_allowed_kinds()
#[tokio::test] async fn box_now_replaces_only_the_now_section()
#[tokio::test] async fn box_now_adds_a_now_section_when_missing()
#[tokio::test] async fn box_now_on_a_missing_entry_names_add()
#[tokio::test] async fn box_close_with_a_non_terminal_status_is_refused()
#[tokio::test] async fn box_close_writes_the_closed_section_and_the_status()
#[tokio::test] async fn box_query_returns_entries_of_that_box_only()
#[tokio::test] async fn box_edit_with_two_live_entries_of_that_title_names_both_paths()
#[tokio::test] async fn box_query_with_no_hit_names_the_box_key_and_its_directory()
```

- [ ] **Step 2: Run, expect FAIL.**
- [ ] **Step 3: Implement `boxes.rs`.** Build each `doc` input as a `serde_json::Value` and call `doc.call(input, ctx)`; no `LibToolContext` is touched.
- [ ] **Step 4: Run, expect PASS.** If `box_close_with_a_non_terminal_status_is_refused` passes without `boxes.rs` code checking the status, record which `doc` check refused it in the test's comment; if no check refuses it, add the check in `box_close` from the readme's `statuses`.
- [ ] **Step 5: Commit** — `"feat(memory): box route for intent verbs through the doc tool (CAP-14)"`.

### Task 5: The `memory` tool

**Files:**
- Modify: `src/tools/memory/mod.rs` (`input_schema`, `is_write`, `call`, `description`, `long_docs`), `src/agent/mod.rs` (the `box_doc` slot, 7 construction sites), `src/server.rs` (fill the slot after `:449`)
- Test: `src/tools/memory/tests.rs`, `src/server.rs` tests

**Interfaces:**
- Consumes: Tasks 3 and 4.
- Produces: on `Agent` (`src/agent/mod.rs`), the field `box_doc: Arc<std::sync::OnceLock<Arc<dyn Tool>>>` plus `pub fn set_box_doc(&self, doc: Arc<dyn Tool>)` and `pub fn box_doc(&self) -> Option<Arc<dyn Tool>>`; `src/server.rs` calls `set_box_doc` with the registered `doc` tool after `tools.extend(adapters_for(lib_ctx))`. `Memory` is unchanged (`pub struct Memory;`).
- Schema enum, in this order: `read`, `list`, `add`, `edit`, `now`, `close`, `drop`, `write`, `delete`, `reviewed`. Properties: `action`, `topic`, `box`, `subject`, `kind`, `content`, `old_string`, `new_string`, `status`, `fields`, `query`, `limit`, `sections`, `force`, `private`, `include_private`, `project_id`. `title`, `bucket` and `id` leave the schema (still read by the unadvertised arms).
- `read`: with `query` and neither `topic` nor `box` → today's `recall` path; with `box` and `query` → `box_query`; else today's read. `list` with `box` → `box_list`. `reviewed` → today's `refresh_anchors` arm.
- `add`/`edit`/`drop` with `topic` resolve the store as `write` does (`resolve_memory_dir`, `private`), refuse a topic that `MemoryReadDirs::inherited_holder` holds and the primary store does not (the `delete` rule at `mod.rs:1350-1365`), call `topic::apply`, then re-embed with `cross_embed_memory` and report its failure in `warnings`, as `write` does today.
- `is_write` is true for `write`, `delete`, `add`, `edit`, `now`, `close`, `drop`, `reviewed`, `remember`, `forget`, `refresh_anchors`.

- [ ] **Step 1: Draft the schema and measure it before any dispatch code.** Change only `input_schema` and `description`, run `scripts/with-slot.sh cargo test --lib tool_surface_report_lengths -- --nocapture`, and read the `memory` row. Expected: total at most 2206. If over, shorten descriptions before going on.
- [ ] **Step 2: Write the failing tests**

```rust
#[test] fn every_advertised_mutating_action_is_a_write_and_reads_are_not() // walk the schema enum; reads = read, list
#[test] fn the_unadvertised_actions_stay_writes_and_stay_dispatched()     // remember, forget, refresh_anchors
#[tokio::test] async fn add_with_neither_topic_nor_box_names_both()
#[tokio::test] async fn add_with_both_topic_and_box_is_refused()
#[tokio::test] async fn add_to_a_topic_held_only_by_main_refuses_and_names_main() // linked-worktree fixture, as the delete test of mod.rs:1350 uses
#[tokio::test] async fn box_actions_without_a_doc_tool_say_the_librarian_runtime_is_absent()
#[tokio::test] async fn topic_actions_work_without_a_doc_tool()
#[tokio::test] async fn read_with_query_returns_what_recall_returns()       // same fixture, same query, same hits
#[tokio::test] async fn add_reports_a_failed_reembed_in_warnings()
#[tokio::test] async fn edit_with_an_absent_old_string_names_the_dirs_it_searched()
```

- [ ] **Step 3: Run, expect FAIL.**
- [ ] **Step 4: Implement the wiring** (the `Agent::box_doc` slot and its two accessors, the `set_box_doc` call in `src/server.rs`, `is_write`, the new `call` arms, `description` and `long_docs` naming all ten advertised actions).
- [ ] **Step 5: Run the new tests, the `memory` tests and the server tests that pin the surface** (`tool_surface_under_budget`, the `ActionContract::Inventory` check, `annotations_agree_with_is_write`). Expect PASS.
- [ ] **Step 6: Commit** — `"feat(memory): add, edit, now, close, drop and reviewed on the memory tool (CAP-14)"`.

### Task 6: Prompt surfaces, docs and the record

**Files:**
- Modify: `src/prompts/builders.rs:247,312`, `src/tools/onboarding.rs:1506`, `src/tools/semantic/semantic_search.rs:675`, `src/prompts/source.md` (the lines that teach `recall` or `refresh_anchors`), the matching fixtures under `tests/fixtures/prompt_surfaces/`, `docs/manual/src/tools/memory.md`, and the hint of `shrink_guard_error` (`src/tools/memory/mod.rs:176`) so it names `add`/`edit` instead of `edit_file`.
- Modify (through `doc`): the bug `docs/issues/2026-11-19-the-memory-tool-cannot-append-to-or-edit-a-topic-every-change-resends-the-whole-file.md` (status, `## Fix`, `## Tests added`; its `unverified` loses the anchor question, answered by the spec's probe) and `CAP-14` in `docs/trackers/capability-proposals.md` (status line and Index row).

- [ ] **Step 1: Find every agent-facing mention** with `grep` for `action=\\?"(recall|refresh_anchors)` and `edit_file.*memories` over `src/` and `tests/fixtures/`. The list above is a floor, not the set.
- [ ] **Step 2: Rewrite each to teach `read` with `query` and `reviewed`**, current situation only. Follow `src/prompts/README.md` for `ONBOARDING_VERSION`.
- [ ] **Step 3: Run the prompt-surface tests** (`-E 'test(prompt_surfaces)'` and `claude_md_stays_within_its_byte_budget`). Expect PASS.
- [ ] **Step 4: Run `./scripts/gate.sh`.** Expect every lane green; read its coverage limits.
- [ ] **Step 5: Update the bug and `CAP-14`** with the commit SHAs and patch-ids (`docs/RELEASE.md` § citing a fix).
- [ ] **Step 6: Commit** — `"docs(memory): prompt surfaces teach read with query and reviewed; CAP-14 and its bug record the fix"`.
