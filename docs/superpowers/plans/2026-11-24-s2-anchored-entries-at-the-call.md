# S2: box entries anchored at a file arrive at the call that names it — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** When a codescout call names a file in its `path` argument, the answer carries one line per live box entry anchored at that file. The answer carries at most 3 lines, and a line goes to each (session, agent) ledger only once.

**Architecture:** A new lookup, `lifecycle::anchored`, reads the live anchored entries of every box from their folders, with a cache keyed by a file-stat fingerprint. `Tool::call_content` captures the call's `path` before the call and runs the lookup before it takes the ledger lock. It hands the result to the post-phase through `PostCtx`. A fifth engine, `anchored-entries`, sits beside `operator-rules` and turns the result into one trailing block, stamping `anchored:<box>/<key>` in the `GuideLedger`.

**Tech Stack:** Rust; the engines registry (`src/engines/`), `GuideLedger`, `lifecycle::collection` loaders.

**Spec:** ADR `docs/boxes/knowledge/adr/2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a.md` (step S2 and its amendments), and the evidence in [[knowledge-log-memory-architecture-session-log]] F-13 (the replay and the code facts). Operator decisions of 2026-11-24: every box, not only `laws`; a cap of N lines per answer; the 8 paths of the S1 reach gap reach nothing on purpose.

## Global Constraints

- Every box, every lifecycle (`ledgers`, `streams`, `temp`), live entries only (`lifecycle::listing::rows`, `live == true`); archived entries and archived collections never.
- An anchor matches by file: the part before `#` equals the call's path, relative to the project root, with forward slashes.
- At most `ANCHORED_SHOWN = 3` lines per answer. The undelivered entries are not stamped, so they arrive on the next call that names the file.
- Once per entry per ledger: the key is `anchored:<box key>/<entry key>`. A subagent has its own ledger (principal `<session_id>/<agent_id>`), so nothing extra is needed for subagents.
- The lookup never fails a call. An error in the lookup delivers nothing and logs at `debug`.
- The lookup runs before `ctx.guide_hints_emitted.lock()`, never under it. Engines stay sync.
- No module under `src/librarian/` or `src/engines/` imports `crate::cli` (B1 removed that cycle; `cli::boxes::names::live_keys` is out of reach).
- Agent-facing text states the current situation only (`src/prompts/README.md`). There is no new tool, so the four prompt surfaces and `ONBOARDING_VERSION` do not change.
- Stage by named files and commit each task at once (`docs/conventions/shared-checkout-commit-sequence.md`). Run `./bundled/fmt-mine.sh` before each commit. Run `./scripts/gate.sh` once at the end.

## Review Focus

1. **A path spelled in another way:** an absolute path under the root, `./src/x.rs`, or a `workspace=` pin to a member project. The lookup must normalise against `project_root_for(ctx.workspace_override)`, and a path outside the root (or with `..`) must deliver nothing. Test in Task 2.
2. **A box write in the same session:** an entry that gains an anchor through `supersede`, or a new entry, must be seen on the next call without a restart. This is the cache invalidation. Test in Task 1.
3. **A buffer ref or a directory as `path`** (`@tool_…`, `src/`): it must deliver nothing and must not touch the disk beyond the fingerprint. Test in Task 2.
4. **A file that 20 entries anchor** (20 is the most entries the replay delivered to one (session, agent) pair, not to one file; today the most entries on one file is 4): the answer carries 3 lines and `+17 more`, and the later calls drain the rest, 3 at a time. Test in Task 2.
5. **A refused or failed call:** `call_content` returns early on `Err` before the fan-out, so a failed edit delivers nothing, and the entry arrives on the next successful call. This is a property to keep. Test in Task 2.

---

### Task 1: `lifecycle::anchored` — the live entries of every box anchored at a file

**Files:**
- Create: `src/librarian/lifecycle/anchored.rs`
- Modify: `src/librarian/lifecycle/mod.rs` (add `pub mod anchored;`)
- Test: in-file `#[cfg(test)] mod tests` (the module style of `listing.rs`)

**Interfaces:**
- Consumes: `load_collection_dir_lenient` (`src/librarian/lifecycle/collection.rs`), `listing::rows`, `layout::{TRACKERS_DIR, ARCHIVE_DIR, Lifecycle}`, `anchor::AnchorTarget::path`.
- Produces:
  ```rust
  #[derive(Debug, Clone, PartialEq, Eq)]
  pub struct AnchoredEntry { pub box_key: String, pub key: String, pub title: String }
  /// Live entries of every box with an anchor on `rel_path` (forward slashes, relative to `root`),
  /// sorted by (box_key, key). Never errors: an unreadable folder or file contributes nothing.
  pub fn anchored_at(root: &Path, rel_path: &str) -> Vec<AnchoredEntry>;
  ```

The index is `HashMap<String /*file*/, Vec<AnchoredEntry>>`, built from every collection folder directly under `docs/trackers/{ledgers,streams,temp}/` (not `archive/`). It is cached in a process-wide `static INDEX: Mutex<HashMap<PathBuf /*root*/, (u64 /*fingerprint*/, Index)>>`. The fingerprint hashes `(rel path, mtime, len)` of every `.md` file in those folders, collected with `std::fs::metadata` (stat only). A mismatch rebuilds the index.

- [ ] **Step 1: Write the failing tests** (fixture: a temp dir with `docs/trackers/ledgers/<box>/readme.md` and entry files, written the way `collection/tests.rs` writes them):
  - `a_live_entry_anchored_at_the_file_is_found`: `anchored_at(root, "src/a.rs") == [AnchoredEntry{box_key:"notes", key:"e1", title:"T"}]`.
  - `a_symbol_anchor_matches_its_file`: an anchor `src/a.rs#f` is found for `"src/a.rs"`.
  - `a_terminal_or_archived_entry_is_not_found`: an entry with a terminal status, and a file under `notes/archive/`, give `[]`.
  - `entries_of_every_lifecycle_are_found_in_box_then_key_order`: one entry in `ledgers/b`, one in `streams/a`, both anchored at `x.md`, give `[a/…, b/…]`.
  - `a_changed_entry_file_is_seen_on_the_next_call`: a call gives `[]`, then the entry file is rewritten with an anchor (its length changes), and the next call finds it.
  - `an_unparsable_entry_file_contributes_nothing_and_the_rest_is_found`.
- [ ] **Step 2:** Run `scripts/with-slot.sh cargo test --lib lifecycle::anchored`. Expected: it does not compile, because `anchored_at` does not exist.
- [ ] **Step 3:** Implement `AnchoredEntry`, `anchored_at`, the fingerprint and the cache in `anchored.rs`.
- [ ] **Step 4:** Run the same command. Expected: 6 passed.
- [ ] **Step 5: Add the instrument** `measure_anchored_at_on_this_repository` (`#[test] #[ignore]`, the precedent is `measure_load_all_decision_boxes_on_this_repository` in `timeline/load.rs`). It prints the cold build time, the warm (fingerprint-only) time over 100 calls, the entry count and the file count. Run it in release: `scripts/with-slot.sh cargo test --release --lib measure_anchored_at -- --ignored --nocapture`. **Budget: a warm call is at most 2 ms.** If the warm time is over the budget, stop and report it; do not tune it inside this task. Write the measured numbers in the commit message.
- [ ] **Step 6:** Commit `src/librarian/lifecycle/anchored.rs` and `src/librarian/lifecycle/mod.rs`: `feat(lifecycle): anchored_at: the live entries of every box anchored at a file, cached by a stat fingerprint`.

### Task 2: the `anchored-entries` engine, wired into `call_content`

**Files:**
- Modify: `src/engines/mod.rs` (a `RetrievalKey::Path` variant, a `Corpus::BoxEntries` variant, `owns_anchored_key`, the `ENGINES` row, the module-doc table row)
- Modify: `src/engines/coordinator.rs` (`PostCtx` fields; the test `ctx()` helper)
- Modify: `src/engines/emitters.rs` (`emit_anchored_entries`, `ANCHORED_SHOWN`)
- Modify: `src/tools/core/types.rs` (in `Tool::call_content`: capture the path before `self.call`, run the lookup before the lock, fill `PostCtx`)
- Test: `src/engines/emitters.rs` tests, `src/engines/mod.rs` tests (registry and disjointness), `src/tools/core/tests.rs` (end to end through `call_content`)

**Interfaces:**
- Consumes: `lifecycle::anchored::{anchored_at, AnchoredEntry}` (Task 1).
- Produces:
  - `PostCtx` gains `pub anchored_path: Option<&'a str>` and `pub anchored: &'a [AnchoredEntry]`. Every existing `PostCtx { … }` literal (`call_content`, `coordinator::tests::ctx`, the emitters tests) sets them to `None` and `&[]`.
  - `pub(crate) const ANCHORED_SHOWN: usize = 3;`
  - `pub(crate) fn emit_anchored_entries(ctx: &PostCtx<'_>, ledger: &mut GuideLedger) -> Emitted`
  - Ledger key `anchored:<box_key>/<key>`. `owns_anchored_key(k) = k.starts_with("anchored:")`.
  - The `ENGINES` row: `id: "anchored-entries"`, `key: RetrievalKey::Path`, `corpus: Corpus::BoxEntries`, `mode: Mode::Push`, `writes_at: &["engines::emitters"]`, `owns_key: owns_anchored_key`, `emit_post: Some(emit_anchored_entries)`. It goes after `operator-rules`.

The block, exact text (one `trailing_block`; `{rest}` is the count of entries still not stamped after this answer):

```
<!-- box entries anchored at {path}, once per agent; read one: codescout box <box> show <key> --full -->
- {box_key} {key}: {title}
+{rest} more arrive on the next call that names this file
```

The last line appears only when `rest > 0`. The engine returns `Declined` when `anchored` is empty or when every entry is already stamped. It never sets `hint`.

The path rule in `call_content`: take `input.get("path").and_then(Value::as_str)` before `self.call`. Skip it when it starts with `@`. Strip the project root (`project_root_for(ctx.workspace_override)`) and a leading `./`, and convert to forward slashes. Skip it when it is still absolute or holds a `..` segment. Run `anchored_at` after `self.call` returns `Ok` and before the lock.

- [ ] **Step 1: Write the failing emitter tests** in `emitters.rs`:
  - `anchored_entries_are_delivered_once_per_ledger`: 2 entries, so the first call gives a block with the header and 2 lines; a second call with the same ledger gives `Declined`.
  - `five_anchored_entries_give_three_lines_then_two`: the first block has 3 lines and `+2 more arrive on the next call that names this file`; the second has 2 lines and no `+` line; the third is `Declined`.
  - `a_second_ledger_gets_the_lines_again`: two `GuideLedger`s (parent and subagent), and both deliver.
  - `no_anchored_entries_is_declined_and_leaves_no_record`: run through `coordinator::run_post`, `deliveries` is empty.
  - `the_anchored_block_starts_on_its_own_line`: `guide_emit::seam_defects` is empty.
- [ ] **Step 2: Write the failing registry tests** in `engines/mod.rs`: extend the engine-id list assertion (line ~377) with `"anchored-entries"`, and add `"anchored:laws/x"` to the keys the disjointness gate checks, so that exactly one engine owns it.
- [ ] **Step 3: Write the failing end-to-end tests** in `src/tools/core/tests.rs`, with a fixture project holding a box entry anchored at `src/a.rs`:
  - `a_read_of_an_anchored_file_carries_the_entry_line`: the content of the call has the header and `- notes e1: T`.
  - `an_absolute_path_under_the_root_is_matched` and `a_dot_slash_path_is_matched`.
  - `a_buffer_ref_a_directory_or_a_path_outside_the_root_delivers_nothing` (`@tool_x`, `src/`, `../a.rs`).
  - `a_failed_call_delivers_nothing_and_the_next_success_does`: a tool that errors, then succeeds, on the same path.
- [ ] **Step 4:** Run `scripts/with-slot.sh cargo test --lib engines:: tools::core::tests`. Expected: it does not compile, or the new tests fail.
- [ ] **Step 5:** Implement the variants, the row, the fields, `emit_anchored_entries` and the `call_content` wiring. Update the `writes_at` docs and the module-doc table in `engines/mod.rs` with the new row.
- [ ] **Step 6:** Run the same command. Expected: all pass. Then `scripts/with-slot.sh cargo test --lib engines guide_hint_tests` to check that the existing engine tests still pass.
- [ ] **Step 7:** Commit the five files: `feat(engines): anchored-entries: a box entry anchored at a file arrives, once per ledger and 3 at a time, at the call that names the file`.

### Task 3: the measure, the ADR amendment, the gate

**Files:**
- Create: a `debug` box entry (kind `recipe`), filed with `codescout box debug add`
- Modify: the ADR (an amendment through `codescout call doc` `update` with `body_edits`, `insert_after` on `## Amendments`)

- [ ] **Step 1:** Run `./scripts/gate.sh` in the background (`run_in_background=true`) and end the turn; the wake hook returns. Expected: every lane exits 0. A red in a test of another area is reported with its name, not fixed here.
- [ ] **Step 2: Write the measure** as a `debug` recipe. It is a query over `tool_calls.deliveries_json` for the engine `anchored-entries`, by (cc_session_id, agent_id) pair, from the first day the release is live. It reports:
  - (a) the share of (pair, entry) combinations at an edit (`edit_code`, `edit_file`, `create_file` on a path the entry anchors) whose entry was delivered on an earlier call;
  - (b) the average bytes per pair, and the p99;
  - (c) reach: the pairs that got at least one line, of all pairs;
  - (d) use: the pairs that run `codescout box <box> show <key>` or `memory` on a delivered key after the delivery.
  First read the shape of `DeliveryRecord` (`src/engines/coordinator.rs`, field `deliveries`) and one real row of `deliveries_json`. Do not assume the JSON shape. The recipe has the fields `question`, `run`, `needs`, `blind_spot`, `source` and `verified_at`, as in `2026-11-23-score-a-duplicate-detection-signal-against-239-labelled`.
- [ ] **Step 3: Write the ADR amendment** (2026-11-24, "S2 built: every box, 3 lines, a new pass rule"). It says:
  - S2 delivers the entries of every box, not only `laws`. In the replay this gives 33.6% reach against 8.7% (F-13).
  - The S2 pass rule of the text above cannot fail, because an edit carries its own path. It is replaced: S2 passes when, over at least 7 days live, (a) is at least 80% and (b) is at most 2 KB on average. (c) and (d) are reported with no threshold.
  - The 8 paths of the S1 reach gap (`CLAUDE.md`, `Cargo.toml`, `.codescout/system-prompt.md`, `src/lsp/client.rs`, `src/memory/anchors.rs`, `src/tools/mod.rs`, `src/util/path_security.rs`, `src/librarian/catalog/audit/mod.rs`) reach no entry on purpose. No entry of any box is about them, and an entry that is about one reaches it by its anchor.
  - The SHA and patch-id of Tasks 1 and 2. The ruling waits for the 7 days.
- [ ] **Step 4:** Commit the ADR file; the `debug` add commits itself. Tell the operator that the release needs `./scripts/rb.sh` and then `/mcp` to go live, and that day 0 of the window is that day.

---

## Out of scope (named so that no task grows into it)

- Anchors on `bugs`, `frictions` and other boxes that anchor nothing today (`anchored_kinds`): a separate decision.
- Matching by symbol (`#symbol` against the call's `symbol` argument).
- Calls that the server does not see: native `Read`/`Edit`, and `run_command` reads.
- The other steps of the ADR (S3 to S5): S2 decides them.
