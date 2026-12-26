---
anchors:
- src/librarian/lifecycle/anchored.rs#build sha256:e8238262de601266623581bea4c711e42f2a74d8f551cc2c393805670edc8ce3
- src/engines/coordinator.rs#run_post_in sha256:54ee7540fd14a8da32be389c9031aeab13424ee77f714529f71343acfb6145b5
- src/engines/coordinator.rs#run_post sha256:fd85816ab232d781fbb5d6416d435c6071b100b1c47b9046f697106ea60c8b94
- src/tools/guide_ledger.rs#GuideLedger/clear sha256:7b6d27008cb70990f21aaf2f191d6012b7f3d2716c2ba36aebed530ad4362006
- src/tools/guide_ledger.rs#GuideLedger/load sha256:c90c30d11afb9714c872fc20fda408e95f917ed5a20d6d9b969f0c35dea29dff
- src/usage/door.rs#record_run sha256:a78d87214069b00a364be1213c055324e14cec7782ea62df25c828ffdfd7121d
- src/tools/core/types.rs#Tool/call_content sha256:a7d5dd793668827e7271a6e069f870b64270f46bf3f8cdfbd32c2402685867ce
- src/engines/mod.rs#ENGINES sha256:dee3190483c4da52e3a2aa1e954be01ce2fdca965a9a2ee51c7c9b9fa2a48e76
---

# Native Tools Deliver the Box — Phase 1 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A native `Read`, `Edit` or `Write` delivers what the three path engines deliver today, once per principal, through one chokepoint function that the MCP path and a new `codescout box at` verb share.

**Architecture:** The three path engines (`anchored-entries`, `stale-anchors`, `anchor-teach`) move behind one chokepoint in `src/engines/path_delivery.rs`. Their stamps move out of the guide ledger into a per-principal sibling file, `anchored-<principal>.json`, guarded by a sidecar lock. `call_content` and the verb both call the chokepoint; the companion mod's existing post-call path runs the verb after a native call and adds its blocks as context. The cold anchored-index build becomes parallel so one verb process fits the latency budget.

**Tech Stack:** Rust (std threads, `std::fs::File::lock`, clap, tokio, rusqlite), the companion mod (TypeScript, `claude-code/testing`) and its hook cores (Node `.mjs`, `node:test`).

**Spec:** `docs/superpowers/specs/2026-12-08-native-tools-deliver-the-box-design.md` (approved 2026-12-08, `a53a8221a`). Phase 1 only (D7). Read the spec before any task.

## Global Constraints

- Phase 1 is additive: the `Read` redirect, the `Write`/`Edit` sandbox and REPL answers, and the guard's refusals stay unchanged (D7).
- The delivery is advice. A failure in the verb or the mod never fails, delays visibly or changes the native call's own result (anti-goal 1).
- A failed lock or read of the anchored ledger degrades to delivering again, never to suppressing (D4).
- The lock is on a sidecar file `<ledger file>.lock`, never on the ledger file itself (D4; measured: 1,026 of 1,200 stamps lost otherwise).
- The verb never loads a ledger through `GuideLedger::load` (its `gc()` scans all 4,441 hint files, about 30 ms) (D4).
- The verb never creates `usage.db` (D5).
- Usage rows of native calls: tool name `native:Read`, `native:Edit`, `native:Write`; `input_json` holds the path under `path` (D5).
- The consumer's box read contract (`box decisions --json`, `box timeline --json`, `schema_version` 1) does not change.
- Latency threshold: p95 about 150 ms per hooked call, measured end to end before ship (§ Measures of the spec).
- No release that changes delivery reaches report-poc before the gate-2 read (window reaches 7 days 2026-12-09 07:44 UTC) is recorded.
- Repository text is English; agent-facing text states the current situation only (`src/prompts/README.md`).
- Each task ends with its targeted tests green via `scripts/with-slot.sh cargo test <filter>` (Rust) or `node --test <file>` / the mod test runner (companion); `./scripts/gate.sh` runs once, in Task 7.
- Commit each task at once, staging each path by name (`docs/conventions/shared-checkout-commit-sequence.md`). Companion changes commit in `../claude-plugins` separately.

## Review Focus

1. **A native `Read` of a file in another repository than the session's.** Expected: the entries of *that* repository's boxes arrive, and the row goes to that repository's `usage.db` (or none if it has no `usage.db`). Test in Task 4 (`at_reads_the_boxes_of_the_files_own_repository`).
2. **A file in a linked worktree.** Expected: the main checkout's boxes and `usage.db` are used, nothing is written in the worktree. Test in Task 4 (`at_maps_a_worktree_file_to_the_main_checkout`).
3. **An installed `codescout` that has no `box at` verb yet (exit 2, `NOT DONE`), or none on PATH.** Expected: the native result is unchanged and no context is added. Test in Task 5 (`an old binary or no binary adds nothing`).
4. **A compaction or `/clear` in the middle of a session.** Expected: an entry delivered before it arrives again on the next native call that names the file. Test in Task 2 (`clearing_the_guide_ledger_removes_its_anchored_sibling`).
5. **A file in no git repository, or a directory, or an image.** Expected: exit 0, no blocks; no row for a file outside any repository. Test in Task 4 (`at_outside_any_repository_writes_nothing`).

---

### Task 1: Parallel cold build of the anchored index (D8)

**Files:**
- Modify: `src/librarian/lifecycle/anchored.rs` (`build`, lines 220-261)
- Test: same file, `mod tests`

**Interfaces:**
- Consumes: nothing new.
- Produces: `build(root, boxes)` unchanged in signature and result; `anchored_at` unchanged.

- [ ] **Step 1: Write the test** `the_index_is_the_same_whatever_order_the_boxes_load_in`: build a fixture with three boxes (reuse `write_box`) where two entries in different boxes anchor the same file; call `anchored_at` twice in fresh index states (call the private `build` directly with `boxes` in forward and in reversed order) and assert the two `Index` maps are equal, and that the entries at the shared file are in `(box_key, key)` order.
- [ ] **Step 2: Run it** — `scripts/with-slot.sh cargo test --lib lifecycle::anchored` — expect PASS on the sequential code (it pins the order contract before the change).
- [ ] **Step 3: Make `build` load the box folders in parallel.** A `parallel_map` helper runs the work of every item on up to eight scoped threads (the caller's among them) that take the next item as they finish one: here `load_box` per entry of `boxes`, each returning its `Vec<(String /*target path*/, AnchoredEntry)>` (empty on a load error, logged as today). Merge into `index` in the order of `boxes`, keep the `!at.contains(&entry)` de-duplication, then run `build_documents` (it reads and parses the specs and plans with the same helper and merges in path order) and the existing sort. No new dependency.
- [ ] **Step 4: Run the anchored tests** — `scripts/with-slot.sh cargo test --lib lifecycle::anchored` — expect all PASS, including `an_unparsable_entry_file_contributes_nothing_and_the_rest_is_found` and `box_entries_come_before_documents`.
- [ ] **Step 5: Commit** — `perf(anchored): load box folders in parallel on a cold index build`.

---

### Task 2: The anchored ledger: a per-principal sibling file behind a sidecar lock (D4)

**Files:**
- Create: `src/tools/anchored_ledger.rs` (register in `src/tools/mod.rs`)
- Modify: `src/tools/guide_ledger.rs` (`sanitize` becomes `pub(crate)`; new `GuideLedger::load_without_gc`; `GuideLedger::clear` cascades)
- Test: `src/tools/anchored_ledger.rs` `mod tests`; `src/tools/guide_ledger.rs` `mod tests`

**Interfaces:**
- Produces:
  - `pub fn GuideLedger::load_without_gc(session_id: &str, dir: Option<PathBuf>) -> GuideLedger` — `load` without the `gc()` call; same file name rule.
  - `pub(crate) fn anchored_ledger_name(principal: &str) -> String` → `format!("anchored-{principal}")`.
  - `pub(crate) fn with_anchored_ledger<R>(dir: &Path, principal: &str, f: impl FnOnce(&mut GuideLedger) -> R) -> R` — creates `dir` if missing; opens `<dir>/<sanitize(name)>.json.lock` (create, never truncate the ledger), `File::lock()` (blocking, exclusive), `GuideLedger::load_without_gc(name, Some(dir))`, runs `f`, drops the lock. If the lock file cannot be opened or locked, runs `f` on `GuideLedger::anonymous(None)` (delivers again).
  - `pub(crate) fn clear_anchored_ledger(dir: &Path, principal: &str)` — under the same lock, removes `<dir>/<sanitize(name)>.json` if present.
  - `GuideLedger::clear` additionally calls `clear_anchored_ledger(parent of self.path, key)` when the ledger has a file path and a key, and its key does not start with `anchored-` or `box-`.

- [ ] **Step 1: Write the failing tests** in `anchored_ledger.rs`:
  - `a_stamp_survives_a_reload`: `with_anchored_ledger(dir, "s1", |l| l.insert("anchored:b/k".into()))`, then a second `with_anchored_ledger` sees `l.contains("anchored:b/k")`.
  - `eight_threads_lose_no_stamp`: 8 threads × 50 iterations, each iteration a separate `with_anchored_ledger(dir, "s1", |l| l.insert(format!("anchored:t{t}/{i}")))`; afterwards one load holds all 400 keys. (This is the spike's lost-stamp case; it must fail if the lock is taken on the ledger file.)
  - `the_lock_is_a_sidecar_file`: after one call, `<dir>/anchored-s1.json.lock` exists and `<dir>/anchored-s1.json` holds the key.
  - `an_unlockable_directory_delivers_again`: `dir` is a regular file (so the lock cannot be created); `with_anchored_ledger` still runs `f`, on a ledger that contains nothing.
- [ ] **Step 2: Write the failing test** in `guide_ledger.rs`: `clearing_the_guide_ledger_removes_its_anchored_sibling` — `GuideLedger::load("s1", Some(dir))` with one topic inserted, an `anchored-s1.json` written through `with_anchored_ledger`; `clear(RearmCause::PostCompact)`; assert `anchored-s1.json` is gone and `anchored-other.json` (another principal) is untouched. Also `load_without_gc_does_not_prune`: an idle ledger file older than `GC_MAX_IDLE_DAYS` survives `load_without_gc` of another name and is removed by `load`.
- [ ] **Step 3: Run them** — `scripts/with-slot.sh cargo test --lib anchored_ledger guide_ledger` — expect FAIL (missing functions).
- [ ] **Step 4: Implement** the five items of **Produces**. `persist` stays as it is (staged sibling + rename); the sidecar lock is what makes the read-modify-write safe.
- [ ] **Step 5: Run them** — same command — expect PASS.
- [ ] **Step 6: Commit** — `feat(ledger): per-principal anchored ledger behind a sidecar lock; clear re-arms it`.

---

### Task 3: The path-delivery chokepoint; `call_content` uses it (D1, D2)

**Files:**
- Create: `src/engines/path_delivery.rs` (register in `src/engines/mod.rs`)
- Modify: `src/engines/coordinator.rs` (`run_post_in`, `run_post`); `src/tools/core/types.rs` (`call_content`, the lookups at ~1872-1950 and the fan-out at ~2035-2070)
- Test: `src/engines/path_delivery.rs` `mod tests`; the existing anchored tests in `src/tools/core/tests.rs` (from line 4049) stay green unchanged

**Interfaces:**
- Consumes: `with_anchored_ledger` (Task 2); `anchored_at`, `doc_drift`, `lacks_anchors`, `anchor::document::in_scope` (existing).
- Produces:
  - `pub(crate) fn run_post_in<'e>(engines: impl IntoIterator<Item = &'e EngineDecl>, ctx: &PostCtx<'_>, ledger: &mut GuideLedger) -> Emission` (was a slice; existing callers with `&[...]` compile unchanged).
  - `run_post` runs the engines of `ENGINES` whose `key` is **not** `RetrievalKey::Path`.
  - `pub(crate) struct PathFacts { pub rel: String, pub anchored: Vec<AnchoredEntry>, pub doc_drift: Option<DocDrift>, pub doc_unanchored: Option<String> }`
  - `pub(crate) fn path_facts(boxes_root: &Path, rel: &str, is_write: bool, held_write: bool) -> PathFacts` — blocking; the three lookups exactly as `call_content` runs them today (document lookups only when `in_scope(rel)`; `lacks_anchors` only for a write that is not held).
  - `pub(crate) fn deliver_path(facts: &PathFacts, ledger: &mut GuideLedger) -> Emission` — runs the `RetrievalKey::Path` engines of `ENGINES` through `run_post_in` with a `PostCtx` whose path fields come from `facts` (`selector: None`, `value: &Value::Null`, `content_topic: None`, `overflowing: false`). Its `deliveries` are filled by `run_post_in`.
  - `pub(crate) fn deliver_path_for(dir: Option<&Path>, principal: Option<&str>, facts: &PathFacts, fallback: &mut GuideLedger) -> Emission` — with both `dir` and `principal`: `with_anchored_ledger(dir, principal, |l| deliver_path(facts, l))`; otherwise `deliver_path(facts, fallback)` (an anonymous client keeps today's behaviour: path keys in its in-memory guide ledger).

- [ ] **Step 1: Write the failing tests** in `path_delivery.rs` (fixture: a project with one box entry anchored at `src/a.rs`, as `anchored_project` in `src/tools/core/tests.rs` builds it; ledgers in a tempdir):
  - `the_mcp_path_then_the_verb_path_delivers_once`: `deliver_path_for(Some(dir), Some("s1"), &facts, &mut guide)` returns one block naming the entry; a second call with a fresh `guide` ledger returns no block (Goal 3, MCP first).
  - `a_stamp_from_another_process_is_seen`: stamp `anchored:<box>/<key>` through `with_anchored_ledger(dir, "s1", ...)` first; then `deliver_path_for(Some(dir), Some("s1"), ...)` returns no block (Goal 3, native first — the case the guide ledger could not serve).
  - `two_principals_each_get_the_entry`: principals `s1` and `s1/agentA` both get the block once.
  - `an_anonymous_client_stamps_its_own_ledger`: `deliver_path_for(None, None, &facts, &mut guide)` delivers, and `guide.contains("anchored:<box>/<key>")`.
  - `the_deliveries_name_the_engine_and_its_keys`: the returned `Emission.deliveries` has one record with `engine == "anchored-entries"` and `ledger_keys == ["anchored:<box>/<key>"]`.
  - `run_post_no_longer_runs_path_engines`: `run_post` with a `PostCtx` carrying `anchored` returns no `anchored-entries` record.
- [ ] **Step 2: Run them** — `scripts/with-slot.sh cargo test --lib path_delivery` — expect FAIL.
- [ ] **Step 3: Implement** the **Produces** items in `coordinator.rs` and `path_delivery.rs`.
- [ ] **Step 4: Route `call_content` through the chokepoint.** Replace the three inlined lookups with one `spawn_blocking(path_facts(...))` (same gating: only when `anchored_path` is `Some`). In the fan-out, keep `run_post` on the guide ledger under its mutex; read the guide ledger's file directory and `key()` there, release the mutex, then call `deliver_path_for(dir, key, &facts, ...)` — for an anonymous guide ledger pass the locked guide ledger as `fallback` instead. Append its `blocks` after the `run_post` blocks (today's order: path engines come last in `ENGINES`) and its `deliveries` after the `run_post` deliveries, before `crate::usage::deliveries::record`.
- [ ] **Step 5: Run the delivery tests** — `scripts/with-slot.sh cargo test --lib path_delivery coordinator emitters core::tests::a_` — expect PASS, including `a_read_of_an_anchored_file_carries_the_entry_line`, `a_directory_path_delivers_nothing`, `a_buffer_ref_a_directory_or_a_path_outside_the_root_delivers_nothing`.
- [ ] **Step 6: Commit** — `refactor(engines): one path-delivery chokepoint; path keys in the anchored ledger`.

---

### Task 4: `codescout box at` and the native usage row (D3, D5, D5a)

**Files:**
- Create: `src/cli/boxes/at.rs`
- Modify: `src/cli/boxes/mod.rs` (dispatch beside `flush::is_flush`), `src/cli/boxes/new.rs` (`"at"` joins `RESERVED_KEYS`), `src/usage/door.rs` (new writer), the box help text (`codescout box help` root lines) 
- Test: `src/cli/boxes/at.rs` `mod tests`; `src/usage/door.rs` `mod tests`

**Interfaces:**
- Consumes: `path_facts`, `deliver_path_for` (Task 3); `cli::call::guide_hints_dir()`; `boxes_root_of`; `current_project::{lookup_git_root, is_linked_worktree, worktree_main_root}`.
- Produces:
  - CLI: `codescout box --json at <path> --kind read|write --tool <Read|Edit|Write> --principal <p> [--agent <id>]`. stdout (with `--json`): `{"blocks": ["<text>", ...]}`; exit 0 also when there is nothing to deliver. Without `--json`: the block texts joined by a blank line.
  - `pub fn record_native(root: &Path, tool: &str, rel_path: &str, started_at: &str, latency_ms: i64, principal: &str, agent_id: Option<&str>, deliveries: &[DeliveryRecord]) -> anyhow::Result<bool>` in `door.rs` — one `tool_calls` row: `tool_name = "native:<tool>"`, `input_json = {"path": rel_path}`, `outcome = "success"`, `cc_session_id = principal`, `agent_id` as an MCP row of the same principal stores it (read `UsageRecorder`'s fill in `src/usage/mod.rs` and mirror it), `deliveries_json` serialized as `crate::usage::deliveries` serializes it, `codescout_sha`/`codescout_dirty` as `record_call` fills them; same root rule and never-create rule as `record_run`.
  - Readers that skip door rows when ranking MCP tools (`is_door_tool_name` callers) also skip the `native:` prefix: add `pub(crate) fn is_native_tool_name(name: &str) -> bool` and use it at the same sites.

- [ ] **Step 1: Write the failing tests** in `at.rs` (git fixtures with `docs/boxes`, a seeded `usage.db` as `door.rs` tests seed it, ledgers in a tempdir passed through a test seam in place of `guide_hints_dir()`):
  - `at_delivers_an_anchored_entry_once_per_principal`: first call → one block naming the entry; second call, same principal → `{"blocks": []}`.
  - `at_reads_the_boxes_of_the_files_own_repository`: the process cwd is another directory; the entry of the file's repository arrives; the row lands in that repository's `usage.db`.
  - `at_maps_a_worktree_file_to_the_main_checkout`: a linked worktree file reads the main checkout's boxes; the row lands in the main `usage.db`; nothing appears under the worktree's `.codescout`.
  - `at_outside_any_repository_writes_nothing`: a file in a tempdir with no `.git` → exit 0, `{"blocks": []}`, no row anywhere. A directory path or a missing file inside a repository → exit 0, `{"blocks": []}`, and one `native:Read` row with `deliveries_json` `[]` (Goal 5: every hooked call leaves a row).
  - `at_on_a_spec_with_drift_delivers_the_drift_block`: a spec under `docs/superpowers/specs/` whose anchor target changed → the `stale-anchors` block arrives on `--kind read`.
  - `at_write_of_an_unanchored_spec_teaches_anchors`: `--kind write` on a live spec with no anchors → the `anchor-teach` block.
  - `at_leaves_exactly_one_row`: after one call the database holds exactly one new row, `tool_name == "native:Read"`, and no `call:box` row for it.
- [ ] **Step 2: Write the failing tests** in `door.rs`: `record_native_writes_the_native_row` (all columns above, including `deliveries_json` containing `"anchored-entries"`), `record_native_without_a_database_creates_nothing`, and `a_native_row_and_an_mcp_row_of_one_subagent_share_their_pair` (the `(cc_session_id, agent_id)` of a `record_native` row for principal `s1/agentA` equals that of a row the `UsageRecorder` records for the same principal).
- [ ] **Step 3: Run them** — `scripts/with-slot.sh cargo test --lib boxes::at usage::door` — expect FAIL.
- [ ] **Step 4: Implement** `at.rs` (root: git root at or above the file, a linked worktree mapped to its main checkout, then `boxes_root_of`; `rel` relative to that root as `anchored_rel_path` computes it; `is_write = kind == write`, `held_write = false`), `record_native`, `is_native_tool_name`, the dispatch, the reserved key and one help line (`at <path>  what rests on a file, once per principal (for harness hooks)`). The generic `call:box` row is not written for `at`.
- [ ] **Step 5: Run them** — same command, plus `scripts/with-slot.sh cargo test --lib boxes::root` (the reserved-key test) — expect PASS.
- [ ] **Step 6: Commit** — `feat(box): codescout box at delivers what rests on a file; native usage rows`.

---

### Task 5: The mod delivers after native `Read`, `Edit`, `Write` (D6)

Repository: `/home/marius/work/claude/claude-plugins` (commit there).

**Files:**
- Create: `codescout-companion/hooks/core/native-delivery.mjs`
- Modify: `codescout-companion/hooks/core/post-tool.mjs` (`postTool` calls it), `codescout-companion/hooks/register.ts` (the post-call regex at ~913 gains `Read|Edit|Write`), `docs/architecture/companion-plugin.md` in the codescout repo (hook inventory line)
- Test: `codescout-companion/hooks/core/post-tool.test.mjs`; `codescout-companion/tests/companion-mod.test.ts`

**Interfaces:**
- Consumes: the verb CLI of Task 4; `io.run(argv, {timeoutMs})` (`hooks/core/io.mjs`).
- Produces: `export async function nativeDeliveryContext(input, io): Promise<string>` — `''` unless `input.tool_name` is `Read`, `Edit` or `Write` and `input.tool_input.file_path` is a string. Principal: `${session_id}/${agent_id}` when `agent_id` is set, else `session_id` (the composition `principalStampInput` uses). Runs `['codescout', 'box', '--json', 'at', file_path, '--kind', tool === 'Read' ? 'read' : 'write', '--tool', tool, '--principal', principal, ...(agent_id ? ['--agent', agent_id] : [])]` with `timeoutMs: 2000`; returns the `blocks` joined by `\n\n`; returns `''` on `null`, a non-zero exit, unparsable stdout or a missing `blocks` array. Never throws.

- [ ] **Step 1: Write the failing tests** in `post-tool.test.mjs` with a fake `io.run`:
  - `a native Read runs the verb and its blocks become context` — asserts the exact argv above (main conversation: no `--agent`) and that `postTool(...).context` contains the block text.
  - `a subagent's Edit names its principal and kind write` — argv holds `--principal s1/a1 --agent a1 --kind write`.
  - `an old binary or no binary adds nothing` — `io.run` returns `{exitCode: 2, stdout: 'NOT DONE — ...'}`, then `null`, then `{exitCode: 0, stdout: 'not json'}`: no context each time, no throw.
  - `other tools never start the verb` — `Grep`, `Bash`, `mcp__codescout__read_file`: `io.run` not called by this check.
- [ ] **Step 2: Run them** — `node --test codescout-companion/hooks/core/post-tool.test.mjs` — expect FAIL.
- [ ] **Step 3: Implement** `native-delivery.mjs` and call it from `postTool` in its own `try` (same pattern as the other checks).
- [ ] **Step 4: Write the failing mod test** in `companion-mod.test.ts`: `a native Read that goes on carries the verb's blocks as context` — with `block_reads` false for the main agent (as the existing test at line 101 sets it up), mock `$.process.run` to answer the verb with `{"blocks":["B1"]}`; the call's result is the native file content and its context holds `B1`. And `a redirected Read does not start the verb` — the default redirect answers through `read_file`, and `$.process.run` is not called with `box at`.
- [ ] **Step 5: Extend the regex** in `register.ts` and run the mod tests with the runner the existing `companion-mod.test.ts` uses (see its header and the repository's test notes) — expect PASS; rerun Step 2 — PASS.
- [ ] **Step 6: Update the hook inventory** in `docs/architecture/companion-plugin.md` (codescout repo): one line under the post-call entries naming `nativeDeliveryContext` and `codescout box at`.
- [ ] **Step 7: Commit** both repositories, each with its own paths: `feat(companion): native Read/Edit/Write deliver what rests on the file` and `docs(architecture): companion post-call path runs codescout box at`.

---

### Task 6: End-to-end benchmark before ship (§ Measures)

**Files:**
- Create: `scripts/bench_native_delivery.sh`
- Modify: the spec's § Measures (a "Phase 1 end-to-end" row set)

**Interfaces:**
- Consumes: the verb of Task 4, built in release from this checkout.

- [ ] **Step 1: Build the release binary in a leased slot** — `scripts/with-slot.sh cargo build --release` (foreground, generous timeout); note the binary path it reports.
- [ ] **Step 2: Write `scripts/bench_native_delivery.sh <binary> <n>`**: for `i` in `1..n`, time one `<binary> box --json at src/tools/core/types.rs --kind read --tool Read --principal bench-$(date +%s%N)-$i` in a fresh process (each a new principal, so each delivers from a cold index and a new ledger), then the same for a spec path; print p50, p95, max per path. Ledgers go to a temporary `XDG_STATE_HOME` so the real `guide_hints` is not touched. It writes `native:Read` rows with a `bench-` principal into this checkout's `usage.db`; say so in the script header.
- [ ] **Step 3: Run it** — `scripts/bench_native_delivery.sh <binary> 50` — record the numbers and the machine load (`uptime`).
- [ ] **Step 4: Decide.** p95 at or under 150 ms on both paths: write the numbers into the spec's § Measures and go on. Over: stop, write the numbers into the spec, and bring them back to the operator; do not build a cache (spec: a design change).
- [ ] **Step 5: Commit** — `docs(specs): native delivery: Phase 1 end-to-end latency` with the script.

---

### Task 7: Gate, notify, hold the release

- [ ] **Step 1: Run the gate** — `./scripts/gate.sh` in the background (`run_in_background=true`), end the turn, wait for the wake. Expected: all lanes green (PYTHON, FMT, CLIPPY, LEAN, DEFAULT).
- [ ] **Step 2: Post a notice** (session-bridge `post_notice`) titled `Native Read/Edit/Write now deliver box entries through codescout box at (Phase 1)`, body: the anchored stamps moved to `anchored-<principal>.json` with a sidecar lock; `native:<Tool>` rows appear in `usage.db`; refs: the spec, this plan, the commits.
- [ ] **Step 3: Hold the release.** Do not run `./scripts/rb.sh` until the operator confirms that the report-poc gate-2 read (at or after 2026-12-09 07:44 UTC) is recorded. Report to the operator that Phase 1 is ready and waiting on that read.
