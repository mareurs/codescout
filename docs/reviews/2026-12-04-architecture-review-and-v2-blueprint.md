# Architectural Review, Empirical Subagent Audits & Clean-Sheet v2 Blueprint

**Date:** 2026-12-04
**HEAD:** `19643905b` (branch `experiments`, `codescout` v0.15.0, release binary `target/release/codescout` = 47 MiB)
**Scope:** Full-system architecture, cross-module cycle-cut map, LSP/cache bottlenecks, Box & `derived.db` scalability, secondary subsystem census, 2025–2026 industry/research validation, and a clean-sheet v2 + Box v2 blueprint.
**Method:** Verified against live source, Cargo configuration, `.codescout/usage.db`, `.codescout/derived.db`, `.codescout/call_edges.db`, `docs/boxes/`, and reconnaissance case law (`R-19`, `R-89`, `R-91`), including four parallel read-only measurement passes. Every metric names its window, filter, and blind spots.

> **Validation addendum (2026-12-05, second session).** The text below is unchanged. Read these corrections first; each one names the box entry that holds the evidence (`codescout box carbon-migration/carbon-migration show <key>`).
>
> - **§1, §4.2.1, §7.2.1 — `call_edges`.** Confirmed: the `call_edges` table is written and never read in production. Not a defect: the project-wide `call_edge_resolutions` wipe is a documented choice (`src/tools/symbol/call_edges/cache.rs:333-338`). Not reproduced: `call_graph` latency; `claude-code` made `25` calls in 30d, median about `1.0 s`. Removing the dead table is low-priority cleanup. [[2026-12-04-edgecache-call-edges-is-write-only-in-production-while-call]]
> - **§1, §4.2.3, §7.2.1 — Socket LSP "bugs".** Part 2 (`init_completed_at`) is not a bug: `LspClient::in_cold_start_window` (`src/lsp/client.rs:995-1001`) keeps socket clients in the window on purpose, and the proposed fix returns false empty answers against a cold server. Part 1 (`did_open` resend) is real but not measured; `48 × 951 KB` is a calculation, and the mux drops the duplicate `didOpen` (`src/lsp/mux/process.rs:576-583`). [[2026-12-04-lspclient-socket-transport-amplifies-did-open-n-times-and]]
> - **§4.2.2 — `references` `14.5%`.** The total mixes five clients, including the `timing` benchmark. For `claude-code` alone, `119 / 469` (`25.4%`) calls took `>= 10 s`. This is the first code-intel latency target. The split of the tail by cause was not checked. [[2026-12-04-references-119-of-469-claude-code-calls-in-30d-took-10-s-or]]
> - **§1, §4.3 — zero-call subsystems.** The `peer` zero comes from the setup (`PeerTool` is registered only when peer is enabled, `src/server.rs:454`). The `library` and `legibility_scan` zeros hold. The `observations` zero was not checked. Every zero is from this one repository. [[2026-12-04-feature-gate-or-archive-low-signal-secondary-subsystems-4-5k]]
> - **§5.1, §5.2, §7.1 — Box v2 and `cs-core`.** The three status "collisions" are per-collection mappings, not shown defects. The `88.5%` buried-knowledge figure has no stated method. `cs-core` as listed is a utils crate. Box v2 adds agent surfaces without naming their IRON LAW cost; `box ready --claim`, composite templates and `freeze` are on hold. [[2026-12-04-target-v2-workspace-dag-cs-core-to-feature-gated-cs-box-and]]
> - **Priority after the overseer boundary review.** The read contract for `box decisions --json` and `box timeline --json` comes before Box v2. [[2026-12-05-codescout-publishes-a-versioned-read-contract-for-box]], [[2026-12-05-codescout-boxes-are-the-one-record-of-decisions-and-tasks]]
> - **Confirmed as written:** the line and file counts, the subsystem LOC, the box census (`7` boxes, `39` collections, `159` anchors), `derived.db` size and its `0` secondary indexes, the prompt budgets, and the commits cited in §2.

---

## 1. Executive Summary

`codescout` presents itself as a Rust MCP server for IDE-grade code intelligence, but at HEAD it has grown into **four distinct layers inside one monolithic crate** (`233,704` production lines + `415,557` inline test lines = `649,261` lines under `src/`, plus `~53.4k` lines in `tests/*.rs`):

1. **Code Intelligence** (`src/lsp/`, `src/symbol/`, `src/ast/`, `src/retrieval/`, `crates/codescout-embed/` — `~22.1k` prod LOC, `9.5%`).
2. **I/O & Execution Wrapper** (`src/tools/` file/shell/buffer layer — `~35k` prod LOC).
3. **Knowledge, Tracking & Project OS** (`src/librarian/`, `src/cli/`, `src/memory/` — `~121.9k` prod LOC, `52.1%`).
4. **Governance, Telemetry & 12 Secondary Subsystems** (`src/prompts/`, `src/usage/`, `src/engines/`, `src/map/`, `src/library/`, `src/observations/`, `src/migrate/`, `src/transcripts/`, `src/operator_rules/`, `src/mcp_resources/`, `src/peer/`, `src/dashboard/`, `src/legibility/`, plus external plugins `codescout-companion` and `buddy`).

### Headline Findings from the Four Measurement Passes

- **Decoupling the monolith is much cheaper than it looks:** `src/ast/` has `0` upward imports, `src/symbol/` has `2`, `src/retrieval/` has `13` (`11` `RecoverableError::with_hint` + `2` `detect_worktree_info`), and `src/lsp/` has `19` (`8` `RecoverableError`, `1` `detect_worktree_info`, `10` `usage::db` writes). Extracting a small `cs-core` crate severs `>80%` of core cycles; the real boundary split inside `memory` is `src/memory/intent/` (`43` `librarian` refs), and almost all of `src/cli/` (`130+` non-box `librarian` refs) belongs with `cs-box`.
- **Two concrete Code-Intel bugs explain historical stalls:**
  1. In `.codescout/call_edges.db`, the `10,146`-row `call_edges` table is **write-only dead data in production** (`lookup_callers`/`lookup_callees` in `src/tools/symbol/call_edges/cache.rs:280-300` have `0` production callers; `96.3%` of rows are May 2026 `'code-explorer'` leftovers). `call_graph` only reads `call_edge_resolutions` (`0` rows), which `EdgeCache::invalidate_file` (`src/tools/symbol/call_edges/cache.rs:344-349`) **wipes project-wide on every single source edit**.
  2. In `src/lsp/client.rs`, `Socket` (mux) transport skips client-side `open_files` dedup (`:1498-1512`), causing `overview_uses` on a 48-symbol file like `src/server.rs` (`951 KB`) to read, JSON-serialize, and send the **entire file 48 times over the Unix socket** (`~45 MB` IPC in one `symbols` call), while `LspClient::connect*` never sets `init_completed_at` (`:987, 1002-1006`), keeping every new MCP client in a false 5-minute `COLD_START_WINDOW`.
- **Box v2 is empirically validated — and `.codescout/derived.db` is fast (`0.26–11.9 ms`) once 5 missing fields/indexes land:** Across `7` boxes and `39` collections (`1,563` entries), `4` boxes are single-collection wrappers (`codescout/pika`, `codescout/hygiene`, `opencode/opencode`, `copilot-frictions/copilot`), `50` status names exist with **3 cross-collection class collisions**, and **201 / 227 (88.5%)** of `*-session-log` entries contain decision/lesson/bug language inside schemas that forbid those `entry_kinds`. Meanwhile, `96.1%` of `derived.db`'s `216.5 MB` is `chunk` + `parse_cache` (mostly non-box `docs/`); box metadata is `<4 MiB` and answers transversal `box context` queries in **3.48 ms median**, but currently lacks `anchors` (`159` anchored entries on disk vs `0` in `derived.db`), collection schemas, `blocked_by` edges, and secondary indexes (`984 ms` unindexed subquery vs `11.9 ms` join).
- **Secondary subsystem audit identifies `~4.5k` prod LOC (`~9.8k` total LOC) ready to feature-gate or archive:** `library` (`0` explicit queries/registrations in 30d despite scanning manifests on every `activate`), `migrate` (`2,919` LOC untouched `>1` month), `observations` (`2,143` LOC, `0` live capture here, coupled into `src/server.rs` and `src/util/fs.rs`), `peer` (`0` calls), and `legibility` (`0` calls) — while protecting brand-new core additions (`src/map/`, `src/transcripts/`, `src/cli/anchor_gate.rs`) and `src/engines/` (`9,079` deliveries).

---

## 2. Reconnaissance Corrections (Verified at HEAD `19643905b`)

1. **Machine-wide `catalog.db` is no longer opened on live startup.** E8-4 landed on 2026-12-04 (`eda2e6ea5`, `b2af228fb`), anchored by `src/librarian/writers_boundary_tests.rs#the_tool_context_holds_no_catalog`. Live operations run on `.codescout/derived.db`; only E8-5/E8-6 remain to delete `src/librarian/catalog/` and `src/cli/cutover.rs`. (`README.md` and `docs/TEAM-ONBOARDING.md` lag behind HEAD.)
2. **Legacy retrieval (`embeddings.db` + `tantivy`) is already gone from live search.** Verified at `src/tools/semantic/semantic_search.rs:859`. Active backends are `VectorBackend::SqliteVec` and `VectorBackend::Qdrant` (`--features server-stack`).
3. **Memory-to-box consolidation is partially shipped.** Proposal `docs/boxes/knowledge/adr/2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a.md` shipped S1 and S1.5 (`laws` box, `entry_cap`, `anchored_kinds`, `lifecycle::listing`); S2 (delivery at edit in `call_tool_inner`) decides S3–S5.
4. **`overview_uses.rs` head-of-line blocking was fixed on 2026-12-01.** Commit `b9be42938` changed `buffered(8)` to `buffer_unordered(8)` at `src/tools/symbol/overview_uses.rs:78`, raising MCP symbol-use counts on `src/server.rs` from `4–9/48` to `47/48`; remaining overhead is the Socket `did_open` amplification and false cold-start window documented in §4.2.
5. **Current prompt budgets:** `TOOL_SURFACE_CHAR_BUDGET = 41_567` (`src/server.rs:6584`), `STATIC_SLICE_CHAR_BUDGET = 1_900` (`src/prompts/mod.rs:4791`), `CLAUDE_MD_BYTE_BUDGET = 6_550` (`src/prompts/mod.rs:3222`).

---

## 3. Empirical Usage & Telemetry Audit (`.codescout/usage.db`)

### 3.1 Dataset Scope & Blind Spots (`R-91`)

- **Window:** `2026-11-04 19:31:01` to `2026-12-04 20:10:38` (30 days; `284,765` rows).
- **Client buckets:** `claude-code` (`182,457` calls across `859` `cc_session_id`s; `43,300` in `>= 2026-11-28`), `<null>` (`69,065`), `door` with `cc_session_id` (`17,139`), `codex-mcp-client` (`6,900` across `42` `cc_session_id`s), `door` without `cc_session_id` (`6,021`, automated hook calls such as `goal-stop-hook.mjs`), benchmark/probe clients (`3,227`).
- **Blind spots:** (1) Single repository (`codescout` itself — builder bias), (2) headless evals mixed with daily sessions, (3) native harness calls bypassing codescout leave no row, (4) MCP `list_resources` / `read_resource` (`src/server.rs:3070-3122`) and 9 non-door CLI subcommands (`transcripts`, `operator-rules`, `observations`, `anchors`, `anchor-gate`, `dashboard`, `migrate-memories`, `rebuild-memory-vectors`, `peer-serve`) do not log to `usage.db`, and (5) historical `output_json` is `NULL` on many rows (`103/129` `call_graph`, `531/1,098` `references`), while `input_json` is populated on `100%` of audited symbol calls.

### 3.2 Tool Mix, Guard Removal Impact & Organic `call:box` Distribution

- **Commodity I/O dominates MCP traffic:** On `claude-code`, `run_command` (`38.6%`), `read_file` (`22.0%`), `grep` (`16.1%`), `edit_file` (`9.4%`), and `create_file` (`1.7%`) represent **87.8% all-time (90.0% last 7d)**.
- **Code-Intel adoption skew:** `symbols` = `6.9%` (`12,512`); `edit_code` dropped `3.2% → 1.7%` after IL-2 relaxed; `references` = `0.3–0.5%` (`469` all-time); `semantic_search` + `search_by_description` = `0.04%` (`80`); `symbol_at` = `47`; `call_graph` = `25` (`0` in last 7d).
- **Guard relaxation eliminated >2,200 wasted turns (`claude-code`, pre-Nov 27 vs post-Nov 28):** `il1_read_overlaps_symbol` `770 → 0`, `il2_structural_edit` `582 → 0`, `il3_pipe_to_trimmer` `404 → 0`, `il3_shell_on_source` `250 → 0`, `worktree_activate_required` `273 → 0`, while real syntax rejections (`edit_would_break_syntax`) stayed minimal (`12 → 4`).
- **Output buffers prove high ROI:** `8,988` emitted buffers vs `10,426` read-back rows on `claude-code`.
- **Session-deduplicated `call:box` check (builder-loop correction):** Raw `call:box` counts (`13,667`) overstate `timeline` (`2,692` calls from **only 8 sessions**) and `decisions` (`1,468` from **15 sessions**). Genuine broad-session verbs are `open` (`2,559` across `497` sessions), `list` (`1,048` / `422` sessions), `find` (`959` / `102`), `add` (`1,020` / `86`), `show` (`606` / `81`), `edit` (`619` / `64`), and `close` (`410` / `60`).
- **Core product gap still untested:** Stage 3 of `.codescout/memories/research/setup-ab-eval.md` showed `2.1×–5.9×` higher cost on 12 easy tasks (driven `38–83%` by the `31k–43k` vs `7.4k` first-turn context tax plus guard refusals); Stage 4b on hard multi-file tasks has **not yet run**.

---

## 4. Deep-Dive Technical Audits (Subagent Measurements)

### 4.1 Monolith Cycle-Cut Inventory & Cargo Dependency Isolation

Scanning all `644` `.rs` files in `src/` (excluding `109` test-only/probe files and `#[cfg(test)]` blocks):

| Source Layer | Upward Prod Hits | Exact Symbols Driving the Coupling |
|---|---:|---|
| `src/ast/` | **0** | Pure leaf over `tree-sitter-*` grammars. |
| `src/symbol/` | **2** | `RecoverableError` [1], `ToolContext` [1] in `src/symbol/query.rs:9,12` *(note: `call_edges` and `call_graph` currently sit in `src/tools/symbol/`, not `src/symbol/`)*. |
| `src/retrieval/` | **13** | `RecoverableError::with_hint` [11], `prompts::detect_worktree_info` [2] (`src/retrieval/config.rs:94`, `src/retrieval/sync.rs:315`). Zero prod refs to `agent`, `librarian`, or `memory`. |
| `src/lsp/` | **19** | `RecoverableError` [8], `prompts::detect_worktree_info` [1] (`src/lsp/servers/mod.rs:68`), `usage::db::*` [10] (`open_db`, `write_lsp_event`, `write_lsp_failure`, `update_lsp_first_response`, `lsp_start_history`). |
| `src/util/`, `src/config/`, `src/fs/` | **7** (+33 side) | `RecoverableError` [2], `run_command::capture_can_serve` [1] (`src/util/path_security.rs:2454`), `param_alias::AliasMap` [1] (`src/fs/mod.rs:470`), `config` ↔ `util` [3], `config` ↔ `workspace` [1] (`src/config/detected_languages.rs:31`), `util/fs.rs` → `observations::server` [10], plus `fs/mod.rs` importing `agent`/`library`/`lsp`/`ast` [14]. |
| `src/agent/` | **90** | `retrieval::*` [50], `RecoverableError` [18], `prompts::{WorkspaceProjectSummary, ProjectStatus, ProjectMap, detect_worktree_info}` [8], `call_edges::cache` [4], `Tool` [3], `librarian::session_registry` [3] (`src/agent/build_check.rs:488`), `AgentRecords` [2], `check_has_index_cached` [1], `ProgressReporter` [1]. |
| `src/librarian/` | **48** | `RecoverableError` [13], `markdown::edit_markdown::*` [8], `ToolContext`/`Tool`/`Availability` [10], `file_summary::*` [4], `AliasMap`/`ProgressReporter`/`resolve_actor`/`response_fits` [12], `agent::acquire_checkout_lock` [1] (`src/librarian/tools/artifact.rs:472`). `0` refs to `server`. |
| `src/memory/` | **66** | `RecoverableError` [11], `file_summary` + `edit_markdown` [12], and **43 `librarian::*` refs strictly confined to `src/memory/intent/boxes.rs` [22] and `src/memory/intent/decisions.rs` [21]**. |

**Architectural boundary lessons for crate extraction:**
1. Moving `RecoverableError`, `detect_worktree_info`, a `TelemetrySink` trait, and markdown heading helpers into `cs-core` immediately makes `ast`, `symbol`, `lsp`, and `retrieval` cleanly acyclic.
2. `memory` cannot move wholesale into `cs-box` while `tools` (`45` refs), `agent` (`6`), and `prompts` (`3`) read topic memories: split `src/memory/intent/` into `cs-box` (or finish S2–S5).
3. Almost all of `src/cli/` (`130+` `librarian` refs across 20 non-box files: `src/cli/trackers.rs`, `src/cli/doc.rs`, `src/cli/cutover.rs`, `src/cli/call.rs`, `src/cli/doctor.rs`, `src/cli/anchors.rs`, `src/cli/key_gate.rs`, `src/cli/hot_view.rs`) belongs in `cs-box`, leaving only `start`, `index`, and `mux` in the core binary.
4. Gating `cs-box`/`librarian` isolates `pulldown-cmark`, `ulid`, `jsonschema`, and `serde_yml` completely, and removes `209/272` `git2` sites and `259/344` `rusqlite` sites from lean builds. (`tree-sitter` + `tree-sitter-bash` remain in core via `src/util/path_security.rs:2314-2316`.)

### 4.2 Code-Intelligence & LSP Bottleneck Audit

1. **Why `.codescout/call_edges.db` (`10,146` rows) never speeds up `call_graph`:**
   - `EdgeCache` (`src/tools/symbol/call_edges/cache.rs:9-41`) maintains two tables: `call_edges` (`10,146` rows: `9,773` from `'code-explorer'` in May 2026, `373` from `'codescout'`) and `call_edge_resolutions` (`0` rows).
   - `CachedResolver::one_hop_at` (`src/tools/symbol/call_graph/mod.rs:489-495`) **only reads `call_edge_resolutions`**. `EdgeCache::lookup_callers` and `lookup_callees` (`cache.rs:280-300`) have **zero production callers**.
   - On every codescout write (`edit_file`, `create_file`, `edit_code`), `Agent::invalidate_call_edges_for` (`src/agent/mod.rs:2478-2505`) calls `EdgeCache::invalidate_file` (`cache.rs:339-352`), which executes `DELETE FROM call_edge_resolutions WHERE project_id = ?1` — wiping the entire project's resolution cache on any source edit (`2,525` writes since the last `call_graph` call on `2026-11-30`).
   - Even before checking the cache, `CallGraph::call` (`src/tools/symbol/call_graph/mod.rs:792-861`) unconditionally runs LSP `document_symbols`, opens SQLite, and walks up to `20,000` files for `language_epoch`.
2. **Why `14.5%` (`159 / 1,098`) of `references` calls took `>= 10s` (`p95 = 29.3s`, `p99 = 45.0s`):**
   - `23` calls cluster at `~45s` (`FIRST_CALL_SETTLE_WAIT = 45s` in `src/tools/symbol/references.rs:285, 720-759`), `29` at `~30s` (`request_with_timeout` 30s in `src/lsp/client.rs:1066`), and `106` at `10–29.5s` (settle polling + `CALL_HIERARCHY_BOUND = 5s` cross-check at `src/tools/symbol/references.rs:292, 842-865` + full-file disk reads per reference at `src/tools/symbol/references.rs:783`).
3. **Two live Socket/Mux bugs in `src/lsp/client.rs`:**
   - **48× full-file `did_open` IPC amplification (`src/lsp/client.rs:1498-1545, 1725`):** On `LspTransport::Socket` (`rust-analyzer` and `kotlin-lsp` muxes), `did_open` skips `open_files` dedup so the mux can dedup — reading from disk, canonicalizing, JSON-serializing, and transmitting the entire file over the Unix socket on **every** symbol in `overview_uses` (`48 × 951 KB ≈ 45.6 MB` for `src/server.rs`).
   - **Perpetual 5-minute cold-start window on mux connections (`src/lsp/client.rs:987, 1002-1006, 1549-1594`):** `LspClient::connect*` never sets `init_completed_at`, so every new MCP process connected to an already-warm mux treats itself as cold for 5 minutes (`not_answered_budget = 5s` instead of `1s`, spinning 200ms retries on legitimately empty `references`).

### 4.3 Secondary Subsystems Census (`23,406` LOC + `1,533` Wrapper LOC)

| Subsystem | Prod / Test LOC | Gated? | 30d Live Signal | Verdict |
|---|---:|---|---|---|
| `src/engines/` | 984 / 1,946 | No | `9,079` deliveries across `248,419` calls | **KEEP-CORE** (primary post-call guidance coordinator) |
| `src/map/` | 356 / 753 | No | Live on every `initialize` & `activate` (`1,051`) | **KEEP-CORE** (2 days old, core status map) |
| `src/mcp_resources/` | 976 / 982 | No | `project_hints` runs on `activate`; `read_resource` unlogged | **KEEP-CORE** (add `usage.db` logging to `read_resource` first) |
| `src/operator_rules/` | 962 / 1,342 | No | `111` engine deliveries | **KEEP-CORE** |
| `src/transcripts/` | 1,068 / 1,269 | No | Unlogged CLI (`2` days old, `14` commits) | **KEEP (re-evaluate in 30d)** — zero `src/server.rs` coupling |
| `src/cli/anchors.rs` + `src/cli/anchor_gate.rs` | 648 / 648 | No | Wired in `scripts/pre-commit-anchor-gate.sh` (`5` days old) | **KEEP (re-evaluate with anchored-specs probe)** |
| `src/dashboard/` | 628 / 674 | **Yes** (`dashboard`) | Off by default | **KEEP GATED** |
| `src/library/` | 1,220 / 1,639 (+461) | No | **`0` explicit registrations/queries** (`2` `scope="all"`); scans manifests on every `activate` | **FEATURE-GATE** (cuts `11`-file cross-cutting tax & `activate` I/O) |
| `src/migrate/` | 997 / 1,922 | No | Legacy CLI only, untouched since `2026-10-31` | **FEATURE-GATE / ARCHIVE** |
| `src/observations/` | 1,665 / 478 (+95) | Linux + opt-in | **`0` live capture** here; hooks `src/server.rs` & `src/util/fs.rs` *(unrelated to `buddy`'s `pika_observations`)* | **FEATURE-GATE** (`observations`) to clean hot paths |
| `src/peer/` | 895 / 642 (+183) | Unix + opt-in | **`0` calls** | **FEATURE-GATE / ARCHIVE** |
| `src/legibility/` | 368 / 344 (+293) | No | **`0` `legibility_scan` calls** | **MOVE-TO-BOX SCRIPT / ARCHIVE** |

---

## 5. Box Architecture Audit & Box v2 Design ("Trait-Typed Relational Packages")

### 5.1 Quantified Flaws in the Current `<box>/<collection>` Model

Auditing all `7` boxes, `39` collections, and `1,563` entries in `docs/boxes/` plus `.codescout/derived.db` (`216.47 MB`):

1. **Collection Schema Silos & Buried Knowledge:**
   - Across `39` collection readmes, there are **33** distinct `entry_kinds`, **50** distinct status names (`43` observed), **24** custom fields, and **0** declared `entry_tags`.
   - Although readmes already map statuses to **4 classes** (`open`: `607` entries, `terminal`: `919`, `deferred`: `28`, `blocked`: `9`), **3 status names have contradictory class mappings across collections** (`blocked` → `blocked` in 4 collections vs `open` in 2; `landed` → `open` in `quality/bugs` vs `terminal` in `codescout/pika`; `proposed` → `deferred` in `knowledge/adr` vs `open` in `codescout/pika`).
   - **Buried knowledge confirmed on `codescout` itself:** None of the `11` `*-session-log` schemas (`227` entries) allow `decision`, `lesson`, or `bug` in `entry_kinds` (only `friction`, `win`, `finding`), yet **201 / 227 (88.5%)** contain decision/lesson/bug language (`401 / 504 = 79.6%` across all `16` streams). Furthermore, `15 / 40` (`37.5%`) explicit `decision` entries sit outside `knowledge/adr`, and root `codescout box decisions` hardcodes `DECISIONS = ["decision"]` (`src/cli/boxes/timeline.rs:608-671`), missing `law`/`gotcha` in `knowledge/laws`.
2. **Stuttering Wrappers vs. Overloaded Umbrella Folders:**
   - Forcing fixed depth 2 (`docs/boxes/<box>/<collection>/`) produced **4 single-collection wrappers** (`codescout/hygiene`, `codescout/pika`, `opencode/opencode`, `copilot-frictions/copilot`) alongside **3 overloaded umbrellas** (`knowledge`: 17 collections, `quality`: 10, `runtime`: 8) containing three separate `probes` collections.
3. **Second-Class Composite Boxes:**
   - A box readme (`kind: box`, e.g. `docs/boxes/knowledge/readme.md`) carries only `title` — no shared tags/areas, no inherited fields, no `freeze`/`end` across collections (`only 1 of 39` collections is `ended`), no multi-collection box templates, and a box-level "check.py" script is never executed (`.codescout/harness.md`).
4. **Under-Exploited `derived.db` (and Why It Is `216.5 MB`):**
   - `chunk` (`126.8 MiB`, `61.6%` — `89%` non-box `docs/`) + `parse_cache` (`71.2 MiB`, `34.5%`) consume **96.1%** of `derived.db`. Actual box tables (`document` `1.86 MiB` + `edge` `1.55 MiB` + `entry_doc` `0.39 MiB`) total **`< 4 MiB`**.
   - Transversal SQLite queries are already sub-12ms (`box context` metadata match: **3.48 ms median**; global `decisions`+`laws`: **0.26 ms median**; `edge` resolution join: **11.88 ms median**), **but `derived.db` currently has `0` secondary indexes** (causing an unindexed correlated key check to take **983.8 ms**), stores **`0` of the `159` on-disk `anchors:`**, stores no collection schemas/status classes, and has **`0` `blocked_by` DAG edges**.

### 5.2 Box v2 Architecture: Three Orthogonal Pillars

1. **Global `Kind Traits` + Non-Conflicting Canonical Classes:**
   - Define 5–6 repo-wide traits (`decision`, `law`, `work`/`bug`, `friction`, `note`, `record`). Any collection can accept `decision` or `law` without redeclaring boilerplate: `decision` automatically brings `anchors`, `revisit_by`, `supersedes`, and global `decisions`/`timeline` visibility regardless of which stream or box recorded it.
   - Reserve core status names (`open`, `blocked`, `deferred`, `closed`, `superseded`, `promoted`) so two collections can never map `blocked` to `open` or `proposed` to conflicting classes.
   - Declare controlled `areas` / `tags` at repo or parent-box level, inherited by child collections and preserved on `promote` / `mv`.
2. **Self-Similar Boxes (Leaf vs. Composite Packages — No More `codescout/pika`):**
   - A folder under `docs/boxes/<name>/` is either a **Leaf Box** (`kind: collection` directly in `docs/boxes/pika/readme.md` with entries, `scripts/`, `files/`) or a **Composite Box** (`kind: box` with shared schema/tags, a box-level "check.py" script that runs across child collections, `status: active | frozen`, and child `<collection>/` folders) — never mixing direct entries and child collections in the same folder, keeping path classification deterministic.
   - Support **Composite Box Templates** (`box new eval-suite my-eval` instantiating `cases/` + `runs/` + `stats/` + `ref` contracts + cross-collection verbs + tests as one portable mini-application) and collection/box **`freeze`**.
   - Key collection readmes in the index by tuple `(box, collection)` (or `<box>:<collection>`), eliminating the `<box>-<collection>` hyphen collision (`a-b/c == a/b-c`).
3. **First-Class Relational & Graph Projections in `derived.db`:**
   - Project `anchors`, collection status-class mappings, normalized `entry_tags`/`areas`, and `blocked_by` (`type: ref`) edges into `derived.db`, and add secondary indexes on `document(key)`, `document(status)`, and `entry_doc(entry_kind)` (keeping box metadata `<5 MiB`).
   - Expose two high-leverage zero-config views:
     - `codescout box context <path_or_area>` (`<5 ms` SQL): returns active `laws` + `decisions` (with `fresh`/`suspect` anchor state), open `bugs`/`residuals`, and unblocked work for that file/area across **every** box.
     - `codescout box ready`: returns `open` work/bug entries with no unresolved `blocked_by` target, plus atomic `--claim` for parallel agents.

---

## 6. External Validation: 2025–2026 Harnesses & Research Trends

1. **Git-Native Storage + Disposable SQLite Cache (`box` vs. Industry):**
   - Directly aligned with the 2025–2026 shift away from authoritative vector DBs toward **git-native trackers** such as **Beads (`bd`)** (versioned repo files + fast local SQLite read-model + `ready` dependency DAGs), **Anthropic Agent Skills** (SKILL.md / `.agents/skills/` progressive disclosure), and **Anthropic Managed Agents** (`.codescout/memories/research/managed-agents-interfaces-20261115.md`: passive durable store vs. host-driven context shaping; *"do not encode assumptions about model weakness, because they expire"*).
2. **Minimalist MCP + CLI / Code Mode:**
   - Matches industry solutions to the **MCP Schema Tax** (Cloudflare/Anthropic **Code Mode** collapsing thousands of schemas to `~1k` tokens; Claude Code **ToolSearch** and Antigravity CLI **native lazy MCP loading**). Even as lazy loading lowers idle schema cost, **compound single-round-trip queries** and `--format json` for REPL/Code Mode remain decisive.
3. **The Uncomfortable Research Challenge (LSP vs. `ripgrep` on SWE-bench / SWE-Explore):**
   - Agent benchmarks consistently show `ripgrep` + `glob` matching or beating raw LSP on cost/reliability because LSP breaks on unbuilt/broken trees (matching Kotlin's `20.4%` fail rate in `usage.db`), carries high tail latency, and misses strings/configs.
   - **Implication:** Raw synchronous LSP is not enough. `codescout`'s durable moat is **tiered, time-budgeted compound intelligence**: instant `ripgrep` + `tree-sitter` (`<20 ms`, works on broken code) → cached/2s-bounded `symbols(with_uses)` (`~4×` measured token reduction) → exact LSP `impact`/`edit_code` for multi-file refactors, coexisting freely with native harness tools across Claude Code, Antigravity CLI, Codex, Cursor, and OpenCode.

---

## 7. Clean-Sheet v2 Architecture & Prioritized Validation Roadmap

### 7.1 Target Workspace DAG (Refined from Subagent Cycle Audit)

```text
crates/
├── cs-core/       # RecoverableError, detect_worktree_info, OutputBuffer, TelemetrySink, markdown sections
├── cs-lsp/        # ast + symbol + call_edges/call_graph + unified LSP mux daemon (fixes Socket did_open & init_completed_at)
├── cs-index/      # SqliteVec/FTS5 + optional Qdrant (server-stack) + codescout-embed (0 upward deps)
├── cs-mcp/        # Thin MCP server; --profile code-intel (5-6 compound tools, <8 KB schema) + optional I/O
└── cs-box/        # Feature-gated crate: librarian + boxes + memory/intent + non-server CLI, ZERO MCP tools
```

### 7.2 Immediate High-ROI Fixes & Falsifiable Validation Experiments

1. **Fix the two verified LSP/Cache bugs (`$0`, immediate):**
   - Deduplicate `did_open` per `(path, disk_signature)` on `LspTransport::Socket` in `src/lsp/client.rs:1498-1545` and initialize `init_completed_at` on warm mux attach (`:987, 1002-1006`).
   - Either wire `call_edges` with per-file invalidation into `call_graph` or stop writing the dead `call_edges` table and narrow `call_edge_resolutions` invalidation (`src/tools/symbol/call_edges/cache.rs:344-349`).
2. **Finish E8-5 / E8-6 & Extend `derived.db` for Box v2:**
   - Delete `src/librarian/catalog/` and `src/cli/cutover.rs`; add secondary indexes (`document(key)`, `entry_doc(entry_kind)`), `anchors`, and collection status classes to `derived.db`; prototype `codescout box context <path|area>` and Leaf Boxes.
3. **Run Stage 4b A/B Eval on Hard Multi-File Tasks (Existential Product Gate):**
   - Compare `bare` vs `codescout --profile code-intel` (no companion hard-deny, no 41 KB schema, no policeman guards) on 10–12 hard tasks (`30–70%` bare failure rate). **Kill/Pivot rule:** if cost exceeds `1.3×` bare without `>= +10%` pass rate, narrow MCP strictly to `symbols(with_uses)`, `impact`, and `edit_code`.
4. **Extract `cs-core` + Feature-Gate Inactive Subsystems:**
   - Move `RecoverableError`, `detect_worktree_info`, and `TelemetrySink` to `cs-core`; gate `library`, `migrate`, `observations`, `peer`, `legibility`, and `librarian`; measure clean/incremental compile times and stripped binary size against the current `47 MiB` baseline.
5. **Validate `box` & S2 Outside `codescout` + Cross-Harness Smoke:**
   - Measure `box context` and S2 (`laws` delivery at edit: pass if `>=50%` coverage at `<=2 KB/session`) on a non-`codescout` repository, and run 5 identical tasks across Claude Code, Antigravity CLI, and Codex without `PreToolUse` hard-denies, alongside the scheduled Dec 11–12 `IL-1`/`IL-2`/worktree evaluations.
