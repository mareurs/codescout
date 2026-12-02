> **Superseded in part.** The spec (`2026-12-02-transcript-search-design.md`) is current. Rulings made while building changed: the sidecar path includes the project (`.meta/<harness>/<profile>/<project>/<session>.json`); `search` never passes a path scope and applies every filter to the nearest chunks; `search` and `sync` print one JSON object each; `--since`/`--until` are UTC and validated; `scope_path`, `search_in` and `chrono` do not appear in the code; `sync` has `--profile`, `--project`, `--session` and `--all`, and skips automated runs by default.

# Transcript Search Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `codescout transcripts sync|search` indexes Claude Code session transcripts (operator and agent text) and answers one query by meaning, with the session, profile and time in every hit.

**Architecture:** An extractor writes markdown segment files plus a metadata sidecar per session into one directory that is a normal codescout project. The existing `codescout index` embeds them, incrementally by chunk. `search` calls `RetrievalClient::search_in` on that project and joins the sidecar into every hit.

**Tech Stack:** Rust, `clap`, `serde_json`, `chrono` (check it is already a dependency before adding anything), the existing `src/retrieval` stack.

**Spec:** `docs/superpowers/specs/2026-12-02-transcript-search-design.md`

## Global Constraints

- Segment size: at most 200 turns (`TURNS_PER_SEGMENT`). Only the last segment of a session changes.
- Output directory: `dirs::data_local_dir()/codescout/transcripts`, mode 0700; its project name is `transcripts`; `.meta/**` is ignored by the index.
- Text layout: `claude-code/<profile>/<project>/<session-id>.<NNNN>.md` (four digits, from 0001). Sidecar: `.meta/claude-code/<profile>/<session-id>.json`.
- Turn header, exactly: `## <YYYY-MM-DDTHH:MM:SS> <operator|agent> <first 8 hex of uuid>`.
- Keep `user` records with typed text and `assistant` text blocks. Drop: `isSidechain`, tool results, tool calls, attachments, API request records, `<system-reminder>`, `<pasted_content>`, `<local-command-*>` blocks, compact summaries; drop a turn under 20 characters after the strip; skip a uuid already written.
- The sidecar offset is a count of source bytes ending at a newline.
- Every hit carries `harness, profile, project, session_id, uuid8, timestamp, speaker, file, start_line, end_line, excerpt, score`, with no flag.
- Default roots: the five `~/.claude*/projects` directories. Profile name = the config directory name.
- No MCP tool, no new vector collection, no backend change.
- All repository text in English. Work in a linked worktree; targeted tests per commit (`scripts/with-slot.sh cargo test --lib transcripts`), the gate once at integration.

## Review Focus

1. A live session is writing the source file: its last line is half written. The offset must stay before it and the next `sync` reads it again. Test in Task 3.
2. The source file is now shorter than the stored offset (replaced or truncated). Rebuild that session from scratch. Test in Task 3.
3. The same uuid appears in two source files (resume or fork). Only the first copy is written. Test in Task 3.
4. A turn contains a line that starts with `## `, and a long turn splits so a later chunk has no header. The speaker and time of a hit come from the nearest strict header above `start_line` in its file, never from the chunk text. Test in Task 4.
5. A profile has no `projects` directory, or a source file is unreadable or has malformed lines. Count and skip; never abort the run. Test in Task 3.

---

### Task 1: Turn types and Claude Code parsing

**Files:**
- Create: `src/transcripts/mod.rs`, `src/transcripts/claude_code.rs`
- Modify: `src/lib.rs` (add `pub mod transcripts;` in the sorted list)

**Interfaces:**
- Produces: in `mod.rs`: `pub enum Speaker { Operator, Agent }` with `as_str(&self) -> &'static str`; `pub struct Turn { pub uuid: String, pub timestamp: String, pub speaker: Speaker, pub cwd: String, pub git_branch: String, pub text: String }`. In `claude_code.rs`: `pub fn strip_noise(text: &str) -> String`; `pub fn parse_record(line: &str) -> Option<Turn>`.

- [ ] **Step 1: Write failing tests in `claude_code.rs`**: `a_typed_user_string_becomes_an_operator_turn`; `an_assistant_text_block_becomes_an_agent_turn`; `tool_results_tool_calls_and_sidechains_are_dropped` (a `user` record with an array of `tool_result`, an assistant record with only `tool_use`, a record with `isSidechain: true`, each returns `None`); `system_reminders_pasted_content_and_local_commands_are_stripped` (text that is only those blocks returns `None`; mixed text keeps the typed part); `a_turn_under_20_characters_is_dropped`; `a_malformed_line_returns_none`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib transcripts::claude_code` — expect FAIL (items not defined).
- [ ] **Step 3: Implement** both functions. The record fields are `type`, `uuid`, `timestamp`, `cwd`, `gitBranch`, `isSidechain`, `message.content` (string, or array of blocks with `type == "text"`). Strip with the three regex-free block scans `<system-reminder>…</system-reminder>`, `<pasted_content…>…</pasted_content…>`, `<local-command-…>…</local-command-…>`.
- [ ] **Step 4: Run** the same command — expect PASS.
- [ ] **Step 5: Commit** (`feat(transcripts): turn type and Claude Code record parsing`).

### Task 2: Layout: paths, header, sidecar

**Files:**
- Create: `src/transcripts/layout.rs`

**Interfaces:**
- Consumes: `Turn`, `Speaker` (Task 1).
- Produces: `pub const TURNS_PER_SEGMENT: usize = 200;` `pub fn segment_path(out: &Path, profile: &str, project: &str, session_id: &str, n: usize) -> PathBuf`; `pub fn meta_path(out: &Path, profile: &str, session_id: &str) -> PathBuf`; `pub fn render_turn(t: &Turn) -> String`; `pub struct Header { pub timestamp: String, pub speaker: Speaker, pub uuid8: String }`; `pub fn parse_header(line: &str) -> Option<Header>`; `pub fn header_above(file_text: &str, line: usize) -> Option<Header>` (1-based line); `#[derive(Serialize, Deserialize, Default)] pub struct SessionMeta { harness, profile, project, session_id, cwd, git_branch, first_ts, last_ts, source_path, source_offset: u64, turns: usize, segments: usize, seen_uuids: Vec<String> }`.

- [ ] **Step 1: Write failing tests**: `segment_path_is_four_digits_from_0001`; `render_then_parse_header_round_trips`; `parse_header_rejects_a_markdown_heading_that_is_not_a_header` (`## Overview`, `## 2026-12-01 operator x`); `header_above_finds_the_nearest_header_for_a_line_in_a_long_turn` (a turn whose text has a `## Notes` line and spans 50 lines; a line 40 lines below the header resolves to that header).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib transcripts::layout` — expect FAIL.
- [ ] **Step 3: Implement.** `parse_header` is a strict match of the header in Global Constraints. `seen_uuids` stores full uuids.
- [ ] **Step 4: Run** — expect PASS.
- [ ] **Step 5: Commit** (`feat(transcripts): segment layout, strict header, session sidecar`).

### Task 3: Incremental sync

**Files:**
- Create: `src/transcripts/sync.rs`
- Modify: `src/transcripts/claude_code.rs` (add discovery)

**Interfaces:**
- Consumes: Tasks 1 and 2.
- Produces: `pub struct SourceFile { pub profile: String, pub project: String, pub session_id: String, pub path: PathBuf }`; `pub fn discover(roots: &[PathBuf]) -> Vec<SourceFile>` (each root is a `…/projects` directory; the profile is the root's parent directory name; `*.jsonl` directly under each project directory; a missing root yields nothing); `#[derive(Default)] pub struct SyncReport { pub sources: usize, pub turns_written: usize, pub skipped_lines: usize, pub skipped_sources: usize, pub rebuilt: usize }`; `pub fn sync_all(out: &Path, roots: &[PathBuf]) -> anyhow::Result<SyncReport>`; `pub fn sync_source(out: &Path, src: &SourceFile, global_seen: &mut HashSet<String>) -> anyhow::Result<SyncReport>`.

- [ ] **Step 1: Write failing tests** in `sync.rs` using a temp directory and inline JSONL: `a_first_sync_writes_segments_and_a_sidecar`; `a_second_sync_on_unchanged_sources_writes_nothing`; `an_appended_source_adds_only_the_new_turns` (the existing segment file keeps its first turns byte for byte); `the_201st_turn_opens_segment_0002`; `a_half_written_last_line_is_not_consumed` (offset points before it; a later append completing the line writes it once) [Review Focus 1]; `a_source_shorter_than_its_offset_is_rebuilt` [2]; `a_uuid_in_two_sources_is_written_once` [3]; `a_malformed_line_and_an_unreadable_source_are_counted_not_fatal`, and `a_root_that_does_not_exist_yields_no_sources` [5].
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib transcripts::sync` — expect FAIL.
- [ ] **Step 3: Implement.** Read the source from `source_offset`, split on `\n`, ignore a final piece with no newline, advance the offset by the bytes of complete lines, append rendered turns to the last segment or open the next. Create directories with mode 0700. `global_seen` is seeded from every sidecar's `seen_uuids` once per `sync_all`.
- [ ] **Step 4: Run** — expect PASS.
- [ ] **Step 5: Commit** (`feat(transcripts): incremental sync of Claude Code sessions`).

### Task 4: Search

**Files:**
- Create: `src/transcripts/search.rs`

**Interfaces:**
- Consumes: `layout::{header_above, SessionMeta, meta_path}`; `RetrievalClient::from_env(Some(&Path))` and `search_in(&self, collection: &str, project_id: &str, overlay_project_id: Option<&str>, query: &str, opts: SearchOpts) -> Result<SearchPage>` (`src/retrieval/search.rs`); `client.config.collection("code_chunks")`.
- Produces: `pub struct SearchArgs { pub query: String, pub project: Option<String>, pub profile: Option<String>, pub session: Option<String>, pub speaker: Option<Speaker>, pub since: Option<String>, pub until: Option<String>, pub limit: usize }`; `#[derive(Serialize)] pub struct TranscriptHit { harness, profile, project, session_id, uuid8, timestamp, speaker, file, start_line, end_line, excerpt, score }`; `pub fn scope_path(profile: Option<&str>, project: Option<&str>, session: Option<&str>) -> String`; `pub fn keep(h: &Header, a: &SearchArgs) -> bool`; `pub async fn search(out: &Path, a: &SearchArgs) -> anyhow::Result<Vec<TranscriptHit>>`.

- [ ] **Step 1: Write failing tests**: `scope_path_narrows_in_profile_project_session_order`; `keep_filters_by_speaker_and_by_inclusive_time_bounds`; `a_hit_in_a_long_turn_takes_its_speaker_and_time_from_the_header_above_it` [Review Focus 4, with a `## ` line inside the turn]; `a_hit_carries_every_field_from_path_header_and_sidecar` (a seeded temp directory with one segment and one sidecar, no index call: the join is a pure function `assemble_hit(file_text, meta, hit)`).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --lib transcripts::search` — expect FAIL.
- [ ] **Step 3: Implement.** `search` over-fetches `limit * 5` (a constant the builder may tune), calls `search_in` with `project_id = "transcripts"` and `SearchOpts.path = Some(scope_path(...))`, reads each hit's file once, resolves the header with `header_above`, filters with `keep`, joins the sidecar, truncates to `limit`.
- [ ] **Step 4: Run** — expect PASS.
- [ ] **Step 5: Commit** (`feat(transcripts): search with metadata in every hit`).

### Task 5: CLI verbs and project bootstrap

**Files:**
- Create: `src/cli/transcripts.rs`
- Modify: `src/cli/mod.rs` (`pub mod transcripts;`), `src/main.rs` (a `Commands::Transcripts { verb }` variant, doc comment as for `Observations`, and a match arm next to it)
- Test: `tests/cli_transcripts.rs`

**Interfaces:**
- Consumes: `sync::sync_all`, `search::search`; the index body of `Commands::Index` in `src/main.rs` (read it: it builds the agent, the client and `SyncOpts`, then syncs).
- Produces: `#[derive(Debug, Subcommand)] pub enum Verb { Sync { #[arg(long)] no_index: bool, #[arg(long)] json: bool }, Search { query: String, #[arg(long)] project: Option<String>, #[arg(long)] profile: Option<String>, #[arg(long)] session: Option<String>, #[arg(long)] speaker: Option<String>, #[arg(long)] since: Option<String>, #[arg(long)] until: Option<String>, #[arg(long, default_value_t = 10)] limit: usize } }`; `pub async fn run(verb: Verb) -> anyhow::Result<()>`; `pub fn output_dir() -> PathBuf`; `pub fn ensure_project(out: &Path) -> anyhow::Result<()>` (writes `.codescout/project.toml` with `[project] name = "transcripts"`, `languages = ["markdown"]`, the `[embeddings]` model, `[ignored_paths] patterns = [".meta/**"]`; leaves an existing file alone).

- [ ] **Step 1: Write failing tests** in `tests/cli_transcripts.rs`: `sync_creates_the_project_file_and_ignores_meta`; `search_prints_one_json_array_and_exits_0` (a seeded directory; no embedder needed for the empty-index case, which prints `[]`); `an_unknown_speaker_is_refused_with_the_two_valid_values`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --test cli_transcripts` — expect FAIL.
- [ ] **Step 3: Implement.** `Sync` runs `ensure_project`, `sync_all` on the default roots, then the same index call as `Commands::Index` on `output_dir()` unless `--no_index`; it prints the `SyncReport` and the index counts. Move the index body into one shared function if that is smaller than duplicating it. `Search` prints the hits as one JSON array.
- [ ] **Step 4: Run** the tests, then `cargo clippy --workspace --all-targets -- -D warnings` on the touched crate — expect PASS.
- [ ] **Step 5: Commit** (`feat(transcripts): sync and search verbs`).

### Task 6: Gold set and measurement (blocks the full run)

**Files:**
- Create: `scripts/evals/transcript-search/questions.yaml`, `scripts/evals/transcript-search/run.py`

**Interfaces:**
- Produces: `questions.yaml` entries `{question, language, session_id, uuid8}`; `run.py` prints `top5 = k/N` and the misses.

- [ ] **Step 1: Draft at least 20 questions** from real operator turns, in Romanian and English, in sessions the operator names. Show the list to the operator and wait for approval.
- [ ] **Step 2: Run `codescout transcripts sync` on `~/.claude-albert` only**, then `python3 scripts/evals/transcript-search/run.py`.
- [ ] **Step 3: Record** `top5` and the misses in the horizon entry. Pass: at least 80%. If it fails, stop and report to the operator; do not switch the model on your own.
- [ ] **Step 4: Measure** extraction share and index speed on `~/.claude`; record them next to the result.
- [ ] **Step 5: Commit** (`docs(evals): transcript search gold set and first measurement`).

### Task 7: Full run and bookkeeping

**Files:**
- Modify: `docs/boxes/knowledge/horizon/2026-12-01-semantic-search-over-claude-code-session-transcripts-one.md` (through the box verbs, not by hand); `src/prompts/README.md` question only

- [ ] **Step 1: Run `codescout transcripts sync`** for all five profiles as a background job (`run_in_background=true`); end the turn and wait for the wake.
- [ ] **Step 2: Run a second `sync`**; expect `turns_written = 0` and `added=0` from the index.
- [ ] **Step 3: Check** `src/prompts/README.md`: does a new CLI verb belong on a prompt surface? If yes, make that change in the same commit; if no, say so in the commit message.
- [ ] **Step 4: Update the horizon entry**: status, the measured numbers, and a pointer to the spec.
- [ ] **Step 5: Run `./scripts/gate.sh`** once, from the integrated branch; fix only reds this work caused and report the rest.
