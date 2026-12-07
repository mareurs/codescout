---
anchors:
- src/tools/core/types.rs#Tool/call_content sha256:34288227375b15be594a56727f1cc5965a51e12320ed819df1ed3391454ef070
- src/usage/mod.rs#UsageRecorder/record_content sha256:85f227a6faaa75cec040567d8757d63e1b20d8e526c283e7efee72ad8ff91e15
- src/tools/semantic/semantic_search.rs#SemanticSearch sha256:db6036d2eea63d3fd059acfd90d09f067b1bbf4cbd335f969cacd84427d638bd
- src/tools/command_summary.rs#unquoted_pipes sha256:4dfd17d9ce97eab6de01dae3e6fb626a5a48a5a9a9331654a9e32ca9bb452803
- src/config/project.rs#ProjectConfig sha256:43ee7076372055188c0d1970a4a1912c84ec4504f88a93218361cb79c9073400
---

# Concept-shaped grep: detector, simulation, attachment and record — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Detect a concept-shaped grep (MCP `grep`, or a `grep`/`rg` command through `run_command`), calibrate the detector by replaying recorded history, then attach the top `search_by_description` hits to the grep answer behind an opt-in switch, and record every decision in `usage.db`.

**Architecture:** A pure Rust detector (`src/concept_search/detect.rs`) and two input parsers feed one async `attach` step. The step runs inside the default `Tool::call_content`, beside the `doc_drift` lookup and before `run_post`, through a new trait method `concept_event` that only `Grep` and `RunCommand` implement. The decision travels to `UsageRecorder` through a fifth task-local sink and becomes a `concept_searches` row linked by `tool_call_id`. A hidden CLI `codescout concept-replay` runs the same code over JSONL, and a Python probe extracts events, labels them and reports a threshold × floor grid.

**Tech Stack:** Rust (tokio, rusqlite, serde_json, clap), Python 3 for the probe (`codescout py`).

**Spec:** `docs/superpowers/specs/2026-12-07-concept-grep-search-design.md`

## Global Constraints

- The detector lives only in Rust. No JS or Python copy of its rules; the probe calls `codescout concept-replay`.
- The grep's own content block stays byte-identical. The attachment is a separate block placed right after the primary block.
- A failure in detection, search or recording never fails the tool call and never changes its primary block.
- Search: `limit` 5, timeout 1500 ms, scoped to the grep's `path` when it has one.
- Switch: `.codescout/project.toml` `[concept_search] enabled`, default `false`. Off: the detector runs and the row says `off`; no search, no block.
- `concept_searches` keeps 30 days, swept with `tool_calls`.
- `grep_files_json` holds at most 50 files.
- `DETECTOR_VERSION` is recorded on every row and every replay line; bump it whenever a rule, weight, `THRESHOLD` or `FLOOR_SCORE` changes.
- No new field on `ToolContext` (about 248 struct literals build it).
- Repository text is English. Commit each task's own paths by name (`git add -- <paths>`; `git commit ... -- <paths>`), never a directory.
- Targeted tests in a worktree run as `scripts/with-slot.sh cargo test <filter>`; the full `./scripts/gate.sh` runs once at integration.

## Review Focus

1. **A precise literal grep** (`CREATE TABLE`, an error message with spaces, `fn main`, `TODO`) must not fire — pinned in Task 1 tests.
2. **A grep on a buffer** (`grep(path="@cmd_abc")`, `grep foo @cmd_abc` through `run_command`) must not fire and must not search — pinned in Tasks 1 and 2.
3. **No index / embedder down / slow embedder** must leave the grep answer unchanged and record `search_error` or `timeout` — pinned in Task 3.
4. **A buffered `run_command` result** (stdout replaced by `output_id`) must still give the hit count from the buffer — pinned in Task 8.
5. **A pinned call** (`workspace` set) must read the switch of the pinned project, not the active one — pinned in Task 7.

---

### Task 1: The detector

**Files:**
- Create: `src/concept_search/mod.rs`, `src/concept_search/detect.rs`
- Modify: `src/lib.rs` (add `pub mod concept_search;`)
- Test: inline `#[cfg(test)] mod tests` in `detect.rs`

**Interfaces:**
- Produces:
  ```rust
  pub const DETECTOR_VERSION: u32 = 2;
  pub const THRESHOLD: f32 = 0.6;      // calibration gate 2026-12-07 (probe entry in quality/probes)
  pub const FLOOR_SCORE: f32 = 0.0;    // stays 0.0: the default search stack returns no hit scores
  #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)] #[serde(rename_all = "snake_case")]
  pub enum Source { McpGrep, RunCommand }
  #[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)] #[serde(rename_all = "snake_case", tag = "kind", content = "path")]
  pub enum Scope { Project, Path(String), File(String), Glob, Buffer, Outside }
  #[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
  pub struct GrepHits { pub lines: usize, pub files: Vec<String> }
  #[derive(Debug, Clone)]
  pub struct GrepEvent { pub source: Source, pub pattern: String, pub ignore_case: bool,
                         pub fixed_string: bool, pub scope: Scope, pub hits: Option<GrepHits> }
  #[derive(Debug, Clone, PartialEq, serde::Serialize)]
  pub struct Verdict { pub score: f32, pub vetoed: bool, pub signals: Vec<&'static str>,
                       pub query: Option<String>, pub reason: &'static str }
  impl Verdict { pub fn fires(&self, threshold: f32) -> bool { !self.vetoed && self.score >= threshold } }
  pub fn detect(event: &GrepEvent) -> Verdict;
  pub fn query_words(pattern: &str) -> Option<String>;
  ```

Rules `detect` applies, in order (the reason string is the first rule that decides):
- Veto `scope_buffer` / `scope_glob` / `scope_outside` / `scope_file` for those scopes (`File` is a grep scoped to one existing file: a search scoped to it can only return the file the agent already greps).
- Veto `regex_syntax` if the pattern contains any of `\ ^ $ . * + ? ( ) [ ] { }` (checked before the word count: `fn\s+main` is one whitespace-free word).
- Veto `code_token` if it contains `::`, `->`, `=>`, `__`, `#[`, `&&`.
- Split the pattern into words on `|` and whitespace. Fewer than 2 words → veto `one_word`.
- Veto `definition_keyword` if the first word (lowercased) is in `cs_heuristics.py::_DEFINITION_FIRST_WORDS` (`fn main`, `struct Config`).
- Veto `short_word` if any word has fewer than 2 characters (`a|b`).
- Veto `identifier` if any word has an inner capital (`[a-z][A-Z]`) or an `_`, or is not all ASCII letters.
- Veto `all_caps` if every word is all upper case (`CREATE TABLE`); one-letter words are already vetoed by `short_word`.
- Veto `literal_message` for a whitespace phrase (no `|`) whose first word starts with an uppercase letter and is not all caps (`Permission denied`, `Internal Server Error`).
- Veto `prose` if, for a whitespace phrase (no `|`), any word is in the function-word list copied from `cs_heuristics.py::_FUNCTION_WORDS`, unless the first word is a question word (`how where what why which when who`).
- Otherwise score the signals and clamp to 1.0: `alternation` 0.6 (words joined by `|`), `phrase` 0.5 (whitespace phrase), `ignore_case_words` +0.2 (`ignore_case` and ≥2 words), `zero_hits` +0.2 (`hits.lines == 0`), `many_hits` +0.1 (`hits.lines > 200`). Reason `scored`.
- `query` = `query_words(pattern)`: the words joined by one space, in pattern order, case kept; `None` when vetoed.

- [ ] **Step 1: Write the failing tests** in `detect.rs`, each building a `GrepEvent` with `Scope::Project`, `hits: None` unless named:
  - `an_alternation_of_plain_words_fires`: `route|forward|resume` → `fires(THRESHOLD)`, `signals` contains `"alternation"`, `query == Some("route forward resume")`.
  - `a_lowercase_phrase_fires`: `retry backoff logic` with `ignore_case` → fires, `"phrase"` (a plain phrase scores 0.5, below the 0.6 threshold).
  - `create_table_does_not_fire`: `CREATE TABLE` → `vetoed`, `reason == "all_caps"`.
  - `an_identifier_does_not_fire`: `parseConfig|load_config` → `reason == "identifier"`.
  - `a_regex_does_not_fire`: `fn\s+main` → `reason == "regex_syntax"`.
  - `quoted_prose_does_not_fire`: `index is not ready` → `reason == "prose"`.
  - `a_question_phrase_is_not_prose`: `where is the retry` → not vetoed.
  - `one_word_does_not_fire`: `retry` → `reason == "one_word"`.
  - `a_buffer_scope_never_fires`: `route|forward` with `Scope::Buffer` → `reason == "scope_buffer"`.
  - `zero_hits_raise_the_score`: same pattern with `hits: Some(GrepHits{lines:0, ..})` scores 0.2 above `hits: None`.
  - Added in fix round 1: `a_definition_keyword_opener_does_not_fire` (`fn main`, `struct Config`), `a_capitalised_message_does_not_fire` (`Permission denied`, `Internal Server Error`), `a_capitalised_alternation_is_not_a_message`, `todo_is_one_word`, `a_one_letter_word_does_not_fire` (`a|b`), `a_code_token_does_not_fire`, `a_glob_and_an_outside_scope_never_fire`, `a_path_scope_can_fire`, `ignore_case_adds_to_a_phrase`, `many_hits_add_a_tenth`, `the_score_never_exceeds_one`.
  - Added at the calibration gate: `a_file_scope_never_fires` (`Scope::File` → `reason == "scope_file"`), `the_threshold_is_0_6_so_a_plain_phrase_does_not_fire` (phrase 0.5 does not fire; alternation scores exactly the f32 `THRESHOLD` and fires).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test concept_search::detect` — expect compile failure (module missing).
- [ ] **Step 3: Implement** the types and `detect` / `query_words` in `detect.rs`; `mod.rs` re-exports them.
- [ ] **Step 4: Run** the same command — expect all 21 PASS.
- [ ] **Step 5: Commit** `feat(concept-search): a pure detector for a concept-shaped grep` with `src/concept_search/mod.rs src/concept_search/detect.rs src/lib.rs`.

### Task 2: Parsing a grep into an event

**Files:**
- Create: `src/concept_search/parse.rs`
- Modify: `src/tools/command_summary.rs` (make `unquoted_pipes` `pub(crate)`)
- Test: inline tests in `parse.rs`

**Interfaces:**
- Consumes: Task 1 types; `crate::platform::posix_tokenize(&str) -> Result<Vec<String>, String>`; `crate::tools::command_summary::unquoted_pipes(&str) -> Vec<(usize, usize)>` (position, depth).
- Produces:
  ```rust
  #[derive(Debug, Clone)]
  pub struct Pending { pub source: Source, pub pattern: String, pub ignore_case: bool,
                       pub fixed_string: bool, pub scope: Scope,
                       pub piped: bool /* depth-0 pipe in the command; false for MCP grep */ }
  pub fn pending_from_grep_input(input: &serde_json::Value, root: Option<&std::path::Path>) -> Option<Pending>;
  pub fn pending_from_command(command: &str, root: Option<&std::path::Path>) -> Option<Pending>;
  pub fn hits_from_grep_value(val: &serde_json::Value) -> GrepHits;
  pub fn hits_from_stdout(stdout: &str, exit_code: i64) -> GrepHits;
  impl Pending { pub fn complete(self, hits: Option<GrepHits>) -> GrepEvent; }
  ```

Decisions:
- `pending_from_grep_input`: `pattern` (string, required), `ignore_case` (bool). Scope: `path` starting with `@` → `Buffer`; a `glob` key → `Glob`; an absolute `path` not under `root` → `Outside`; another `path` → `Path(path relative to root)`, or `File(..)` when it is an existing file under `root` (calibration gate; `root` None keeps `Path`); none or `"."` → `Project`.
- `pending_from_command`: drop one leading `cd <dir> &&`; take the text before the first depth-0 pipe; tokenize; command word (path prefix stripped) must be `grep`, `egrep`, `fgrep` or `rg`, else `None`. Flags: `-i`/`--ignore-case`; `-F`/`--fixed-strings` and `fgrep` → `fixed_string`; `-e PAT`/`-ePAT`/`--regexp=PAT` give the pattern; combined short flags (`-rni`) are split; value-taking flags come from `grep --help` / `rg --help` (per command: `-r` and `-E` take a value only in `rg`; `-A -B -C -m` both; rg `-g -t -T -j -M -d`; long `--glob --iglob --include --exclude --exclude-dir --type --max-depth --color ...`); `-g`, `--glob`, `--iglob`, `--include` → `Glob`; `-f`/`--file` (patterns from a file) → `None`; the first non-flag word is the pattern when no `-e`; the rest are paths. Shell redirection words (`2>/dev/null`, `2>&1`, `>f`, bare `>` with its target) are dropped; the command ends at the first unquoted `;`, `&&` or `||`. A backslash inside double quotes → `None` (`posix_tokenize` drops it, so the parsed pattern would differ from the shell's). `piped` is true when a depth-0 pipe exists. Scope: any `@` path → `Buffer`; glob → `Glob`; a `cd` to an absolute directory outside the root, or a path starting with `..` → `Outside`; two or more paths → `Project`. `grep` with no path and no `-r`/`-R` reads stdin → `None`. Tokenize error → `None`.
- `hits_from_grep_value`: `lines` = `total`; files from `file_groups[].file`, else `matches[].file` (distinct, in order), else `files[].file` when `files` is an array.
- `hits_from_stdout`: exit code 1 → zero hits; otherwise `lines` = non-empty lines, files = distinct text before the first `:` of each line (the whole line when it has no `:`), a leading `./` stripped, an all-digit prefix (a single-file `-n` grep) skipped; an absolute path stays absolute.

- [ ] **Step 1: Write the failing tests:**
  - `grep_input_with_a_buffer_path_is_buffer_scope`: `{"pattern":"a|b","path":"@cmd_1"}` → `Scope::Buffer`.
  - `grep_input_with_a_glob_is_glob_scope`: `{"pattern":"a b","glob":"*.rs"}` → `Scope::Glob`.
  - `grep_input_with_a_sub_path_keeps_it`: `{"pattern":"a b","path":"src/tools"}` → `Scope::Path("src/tools")`.
  - `command_rg_with_combined_flags`: `rg -ni 'retry|backoff' src` → pattern `retry|backoff`, `ignore_case`, `Scope::Path("src")`.
  - `command_after_cd_is_parsed`: `cd sub && grep -rn "a b" .` → pattern `a b`, `Scope::Project`.
  - `command_pattern_from_e_flag`: `grep -r -e foo -i lib/` → pattern `foo`, `ignore_case`, `Scope::Path("lib/")`.
  - `command_grep_on_a_buffer_is_buffer_scope`: `grep -n foo @cmd_abc` → `Scope::Buffer`.
  - `command_grep_without_a_path_is_not_an_event`: `grep foo` → `None`.
  - `command_that_is_not_grep_is_not_an_event`: `cargo test | grep foo` → `None`.
  - `hits_from_file_groups_shape`, `hits_from_matches_shape`, `hits_from_files_mode_shape`: one `Value` each, built like `src/tools/grep.rs` builds it, with the expected `lines` and `files`.
  - `stdout_exit_one_is_zero_hits` and `stdout_lines_give_distinct_files`: `"a.rs:1:x\na.rs:2:y\nb.rs:3:z\n"` → `lines 3`, files `["a.rs","b.rs"]`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test concept_search::parse` — expect compile failure.
- [ ] **Step 3: Implement** `parse.rs` per the decisions above; `unquoted_pipes` becomes `pub(crate)`.
- [ ] **Step 4: Run** the same command — expect all PASS; also `scripts/with-slot.sh cargo test command_summary` stays green.
- [ ] **Step 5: Commit** `feat(concept-search): parse an MCP grep or a grep/rg command into an event` with `src/concept_search/parse.rs src/concept_search/mod.rs src/tools/command_summary.rs`.

### Task 3: The attachment step

**Files:**
- Create: `src/concept_search/attach.rs`
- Test: inline tests in `attach.rs`

**Interfaces:**
- Consumes: Task 1 and 2 types; `crate::tools::semantic::semantic_search::SemanticSearch` (`Tool::call(&self, Value, &ToolContext) -> anyhow::Result<Value>`, result `{results:[{file_path,start_line,end_line,content,score?}], total, truncated}`).
- Produces:
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)] #[serde(rename_all = "snake_case")]
  pub enum Outcome { NotConcept, Off, Attached, NoHits, Timeout, SearchError }
  #[derive(Debug, Clone, PartialEq, serde::Serialize)]
  pub struct AttachedHit { pub path: String, pub start_line: u64, pub end_line: u64, pub score: Option<f64> }
  #[derive(Debug, Clone, serde::Serialize)]
  pub struct Decision { pub source: Source, pub pattern: String, pub scope: Scope, pub verdict: Verdict,
                        pub fired: bool, pub hits_in: Option<GrepHits>, pub outcome: Outcome,
                        pub error: Option<String>, pub attached: Vec<AttachedHit>,
                        pub attached_bytes: usize, pub search_ms: Option<u64> }
  pub struct Policy { pub enabled: bool, pub emit_block: bool, pub threshold: f32, pub floor: f32, pub force_search: bool }
  pub(crate) fn classify(
      res: Result<anyhow::Result<serde_json::Value>, tokio::time::error::Elapsed>,
      hits_in: Option<&GrepHits>, floor: f32,
  ) -> (Outcome, Option<String>, Vec<AttachedHit>);
  pub async fn attach(ctx: &crate::tools::ToolContext, event: GrepEvent, policy: &Policy) -> (Decision, Option<String>);
  pub fn render_block(hits_in: Option<&GrepHits>, query: &str, attached: &[AttachedHit]) -> String;
  pub const SEARCH_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(1500);
  pub const SEARCH_LIMIT: usize = 5;
  ```

Behaviour of `attach`: run `detect`; `fired = verdict.fires(policy.threshold)`. Not fired and not `force_search` → `NotConcept`. Fired and `!policy.enabled` and not `force_search` → `Off`. Otherwise call `SemanticSearch.call(json!({"query": q, "limit": SEARCH_LIMIT, "path": <Scope::Path value if any>}), ctx)` under `tokio::time::timeout(SEARCH_TIMEOUT, …)` and pass the result to `classify`: elapsed → `Timeout`; `Err(e)` → `SearchError` with `format!("{e:#}")`; `Ok(v)` → map `results`, drop hits with `score < floor` (a hit with no score is kept) and hits whose `file_path` is in `hits_in.files`; none left → `NoHits`; else `Attached`. `attach` then renders the block with `render_block` and sets `attached_bytes = block.len()`. Only `Attached` with `policy.emit_block` returns `Some(block)`. The live paths use `emit_block: true`; the replay uses `enabled: true, emit_block: false`, so it searches and records hits but renders nothing.

`render_block` text (exact):
```
grep found {N} lines; this looks like a concept search, so search_by_description("{query}") adds:
  {path}:{start}-{end}  {score:.2}
```
`{N}` is `hits_in.lines`, or `grep found an unknown number of lines` when `hits_in` is `None`; a hit with no score prints `-` in the score column.

- [ ] **Step 1: Write the failing tests:**
  - `render_block_exact_text`: two hits, one without score → exact expected string.
  - `a_vetoed_event_is_not_concept_and_searches_nothing`: `CREATE TABLE`, a `ToolContext` from the existing test builder → `Outcome::NotConcept`, `search_ms == None`, block `None`.
  - `a_fired_event_with_the_switch_off_is_off`: `route|forward|resume`, `enabled: false` → `Outcome::Off`, block `None`.
  - `classify_maps_elapsed_err_empty_and_filtered`: pure, four cases — an `Elapsed` → `Timeout`; `Ok(Err(anyhow!("no index")))` → `SearchError` with `error == Some("no index")`; `Ok(Ok(json!({"results":[]})))` → `NoHits`; `Ok(Ok(..))` with three results where one is below `floor` and one is in `hits_in.files` → `Attached` with the one remaining hit. (Get an `Elapsed` from `tokio::time::timeout(Duration::ZERO, std::future::pending::<()>()).await`.)
  - `a_fired_event_whose_search_fails_leaves_no_block`: same event, `enabled: true, emit_block: true`, a temp project with no index and `[embeddings] url = "http://127.0.0.1:9/v1"` (a closed port, so no model loads) → block `None`, `outcome` is `SearchError` or `NoHits` (the store decides which; `classify` pins the mapping).
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test concept_search::attach` — expect compile failure.
- [ ] **Step 3: Implement** `attach.rs`. Find the test `ToolContext` builder used by `src/tools/semantic/tests.rs` and reuse it.
- [ ] **Step 4: Run** — expect PASS.
- [ ] **Step 5: Commit** `feat(concept-search): attach semantic hits to a fired grep, with a decision record` with `src/concept_search/attach.rs src/concept_search/mod.rs` (and `detect.rs` if the derive changed).

### Task 4: The replay CLI

**Files:**
- Create: `src/cli/concept_replay.rs`
- Modify: `src/cli/mod.rs` (module), `src/main.rs` (a `#[command(hide = true)]` variant `ConceptReplay` and its dispatch)
- Test: `tests/concept_replay_cli.rs` (or inline, following how other `src/cli/*` commands are tested)

**Interfaces:**
- Consumes: Tasks 1–3.
- Produces: `codescout concept-replay [--project <dir>] [--search-min-score <f32>]`. Reads JSONL on stdin, writes JSONL on stdout, one line per input line, in order.
  - Input line: `{"id": "<str>", "source": "mcp_grep"|"run_command", "input": {…tool input…}, "hits": {"lines": N, "files": [..]} | null, "force_search": bool}`.
  - Output line: `{"id", "detector_version", "parsed": bool, "pattern", "scope", "score", "vetoed", "signals", "reason", "query", "outcome", "error", "hits": [AttachedHit…], "search_ms"}`. `parsed: false` (and nothing else but `id`) when the parser returns `None`.
  - Policy: `enabled: true`, `emit_block: false`, `threshold: --search-min-score` (default `0.0`), `floor: 0.0`, `force_search` from the line. So the replay searches every non-vetoed event at or above the minimum score plus every forced one, and the probe applies `THRESHOLD`/`FLOOR_SCORE` candidates offline.
  - The `ToolContext` is built once: `Agent::new(Some(root)).await?`, `crate::lsp::LspManager::new_arc()`, a fresh `OutputBuffer`, `progress: None`, `peer: None`, default `section_coverage` and `guide_hints_emitted`, `workspace_override: None`.
  - Never opens `usage.db`.

- [ ] **Step 1: Write the failing test** `replay_reports_a_veto_and_a_parse_failure`: run the binary (`env!("CARGO_BIN_EXE_codescout")`) in a temp project with two lines — `{"id":"a","source":"mcp_grep","input":{"pattern":"CREATE TABLE"},"hits":null,"force_search":false}` and `{"id":"b","source":"run_command","input":{"command":"ls"},"hits":null,"force_search":false}` — assert two output lines: `a` has `"vetoed":true,"reason":"all_caps","outcome":"not_concept"`; `b` has `"parsed":false`. Assert the temp project has no `.codescout/usage.db` afterwards.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test --test concept_replay_cli` — expect FAIL (unknown subcommand).
- [ ] **Step 3: Implement** the command.
- [ ] **Step 4: Run** — expect PASS. Then run it by hand once on this repository: `printf '%s\n' '{"id":"x","source":"mcp_grep","input":{"pattern":"retry|backoff"},"hits":null,"force_search":false}' | cargo run -q -- concept-replay` and check the line has `"outcome":"attached"` or `"no_hits"` with `hits` filled (the switch does not stop a replay search).
- [ ] **Step 5: Commit** `feat(concept-search): a hidden concept-replay command for calibration` with the three paths.

### Task 5: The calibration probe, and the calibration gate

**Files:**
- Create (scratch, then attached): `concept_search_probe.py`
- Box entry: `quality/probes`, attached script

**Interfaces:**
- Consumes: Task 4's command and line formats.
- Produces: a probe entry; `codescout py <script> simulate [--days 30] [--k 5] [--sample 500] [--seed 7]` prints the report; `codescout py <script> live [--days 14] [--k 5]` is added in Task 9.

Decisions:
- **Events.** `usage.db` `tool_calls` rows with `tool_name='grep'` (input from `input_json`; hits parsed from the rendered `output_json` text: the header `N matches in M files` then `count  path` lines, or `path:line` lines), and rows with `tool_name='run_command'` whose `input_json.command` the replay parses. Transcripts: `~/.claude*/projects/<project-dir>/*.jsonl` `tool_use` blocks named `Grep` (mapped to grep input as the companion mod maps it: `pattern`, `path`, `glob`, `-i`→`ignore_case`) and `Bash` (as `run_command` input).
- **Dedup.** A transcript `Grep` and a `tool_calls` `grep` row of the same session (`cc_session_id` = transcript `sessionId`) with the same pattern within 5 s are one event; keep the `tool_calls` one. A transcript tool use whose `tool_result` has `is_error` and a guard-refusal text is dropped.
- **Next K calls.** From the transcript, the next K `tool_use` blocks of the same session. Opened files: `Read.file_path`, `read_file.path`, `symbols.path`, `edit_code.path`, `edit_file.path`, `Edit/Write.file_path`, made relative to the project root.
- **Label.** win = an opened file is in the replay's `hits` paths and not in the grep's hit files. Events whose opened files no longer exist at HEAD are dropped and counted.
- **Search set.** Every event whose replay is not vetoed and has `score >= 0.3`, plus a seeded random sample of `--sample` vetoed or lower-score events with `force_search: true`.
- **Report.** For threshold in `0.3..=0.9` step 0.1 × floor in `{0.0, 0.2, 0.3, 0.4, 0.5}`: fired count and rate, wins, precision, recall estimate (wins above threshold / (wins above threshold + sample wins × population/sample size)), mean attached bytes; split by source (`mcp_grep`, `run_command`, transcript `Grep`, transcript `Bash`). Also: dropped counts by cause, `DETECTOR_VERSION`, the seed, and the count of wins that sit in a run of ≥2 greps of the same session within 10 calls sharing a word (the v2 "repeat" signal question). Print the three blind spots of the spec's §6.

- [ ] **Step 1: Write the script** with a `--self-test` mode that runs the label and dedup functions over an inline fixture (two transcript lines and one `tool_calls` row that dedup to one event, one win, one non-win) and exits non-zero on a mismatch.
- [ ] **Step 2: Run** `codescout py concept_search_probe.py --self-test` — expect `self-test ok`.
- [ ] **Step 3: Run** `codescout py concept_search_probe.py simulate` on this repository; save the report to the scratchpad.
- [ ] **Step 4: File the probe** with `codescout box quality/probes add` per that box's readme (title is the question, **Measures**, **Run**, **Know before you run it**, tags `["probe"]`, a topic from `codescout box list`), attaching the script with `--attach`. Run the commit line it prints.
- [ ] **Step 5: Calibration gate — STOP.** Show the operator the report. The operator picks `THRESHOLD` and `FLOOR_SCORE`. Set both constants in `detect.rs`, bump `DETECTOR_VERSION` to 2, re-run the Task 1 tests (adjust only the tests that assert scores relative to `THRESHOLD`), and commit `feat(concept-search): calibrated threshold and floor from the replay report` with `detect.rs`. Do not start Task 6 before this.

### Task 6: The `concept_searches` table and the fifth sink

**Files:**
- Modify: `src/usage/db.rs` (DDL in `open_db`, retention sweep, tests), `src/usage/mod.rs` (`record_content`, `write_content`), `.claude/skills/analyze-usage/SKILL.md`
- Create: `src/usage/concept_rows.rs`

**Interfaces:**
- Consumes: `crate::concept_search::Decision`.
- Produces:
  ```rust
  // src/usage/concept_rows.rs
  tokio::task_local! { pub(crate) static CONCEPT_SINK: std::cell::RefCell<Option<crate::concept_search::Decision>>; }
  pub(crate) fn record(decision: crate::concept_search::Decision);     // try_with; no-op outside a scope
  pub(crate) fn row_written(conn: &rusqlite::Connection, d: &crate::concept_search::Decision, tool_call_id: i64) -> rusqlite::Result<()>;
  ```
  `write_content` gains a last parameter `concept: Option<&crate::concept_search::Decision>`; after the `tool_calls` insert it calls `row_written(&conn, d, conn.last_insert_rowid())` and logs (never returns) an error.

DDL, created by `open_db` with `IF NOT EXISTS`:
```sql
CREATE TABLE IF NOT EXISTS concept_searches (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  called_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%d %H:%M:%f','now')),
  tool_call_id INTEGER NOT NULL, source TEXT NOT NULL, detector_version INTEGER NOT NULL,
  pattern TEXT NOT NULL, query TEXT, scope TEXT NOT NULL,
  score REAL NOT NULL, fired INTEGER NOT NULL, signals_json TEXT NOT NULL, reason TEXT NOT NULL,
  grep_hit_lines INTEGER, grep_hit_files INTEGER, grep_files_json TEXT,
  outcome TEXT NOT NULL, error TEXT, hits_json TEXT,
  attached_bytes INTEGER NOT NULL DEFAULT 0, search_ms INTEGER);
CREATE INDEX IF NOT EXISTS idx_concept_searches_called_at ON concept_searches(called_at);
CREATE INDEX IF NOT EXISTS idx_concept_searches_tool_call_id ON concept_searches(tool_call_id);
```
`scope` stores the kind (`project`, `path`, `glob`, `buffer`, `outside`); `grep_files_json` the first 50 files.
Retention: one more statement after `RETENTION_SWEEP_SQL` runs (and after its `pika_observations` variant), as a named constant `CONCEPT_RETENTION_SWEEP_SQL = "DELETE FROM concept_searches WHERE called_at < datetime('now', '-30 days')"`.

- [ ] **Step 1: Write the failing tests:**
  - `a_concept_decision_recorded_in_scope_becomes_a_row_linked_to_its_call` (in `src/usage/mod.rs` `content_tests`, next to the deliveries tests): run `record_content` with a closure that calls `concept_rows::record(<a fired Decision>)`; assert one `concept_searches` row whose `tool_call_id` equals the new `tool_calls.id`, with `outcome`, `pattern`, `fired` as given.
  - `a_call_with_no_concept_decision_writes_no_concept_row`: same without `record` → zero rows.
  - `grep_files_json_is_capped_at_50`: a decision with 80 files → 50 in the column.
  - Extend `the_retention_sweeps_are_served_by_the_called_at_index` to plan `CONCEPT_RETENTION_SWEEP_SQL` and require `idx_concept_searches_called_at`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test usage::` — expect the new tests FAIL, and `analyze_usage_clear_step_names_exactly_the_tables_open_db_creates` plus the every-column test FAIL once the DDL is in.
- [ ] **Step 3: Implement** the DDL, the sink, the fifth scope in `record_content` (same shape as the other four: fresh `None`, drained inside the scope), the `write_content` parameter and call, the sweep. Update `SKILL.md`: add `DELETE FROM concept_searches;` to the clear step and name every new column in a query or in the unqueried-columns line.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test usage::` — expect all PASS.
- [ ] **Step 5: Commit** `feat(usage): a concept_searches row per concept decision, linked by tool_call_id` with the five paths.

### Task 7: The switch and the wiring in `call_content`, for MCP `grep`

**Files:**
- Modify: `src/config/project.rs` (`ConceptSearchSection`, field on `ProjectConfig`), `src/tools/core/types.rs` (trait method, `call_content` step), `src/tools/grep.rs` (`concept_event`, description), `.codescout/project.toml` (opt in this project)
- Test: `src/tools/grep.rs` tests module or a new `src/tools/grep_concept_tests.rs` registered like `grep_hidden_note_tests.rs`

**Interfaces:**
- Consumes: Tasks 2, 3, 6.
- Produces:
  ```rust
  // src/config/project.rs
  #[derive(Debug, Clone, Default, Serialize, Deserialize)]
  pub struct ConceptSearchSection { #[serde(default)] pub enabled: bool }
  // ProjectConfig: #[serde(default)] pub concept_search: ConceptSearchSection,
  // Tool trait, default None:
  fn concept_event(&self, _input: &Value, _ctx: &ToolContext) -> Option<crate::concept_search::Pending> { None }
  ```
- `call_content` step (default body only): capture `let concept_pending = self.concept_event(&input, ctx);` before `self.call` consumes `input`, next to `named_path`. After the call succeeds, before the path-strip loop: if `Some(p)`, compute `hits` (`Source::McpGrep` → `hits_from_grep_value(&val)`; `Source::RunCommand` → Task 8), read `enabled` with `ctx.agent.with_project_at(ctx.workspace_override.as_deref(), |p| Ok(p.config.concept_search.enabled)).await.unwrap_or(false)`, run `attach(ctx, p.complete(hits), &Policy{enabled, emit_block: true, threshold: THRESHOLD, floor: FLOOR_SCORE, force_search: false})`, call `crate::usage::concept_rows::record(decision)`, and keep the block. Insert the block as `Content::text` immediately after the primary block in the returned `Vec`, before the engine blocks.
- `Grep::concept_event` returns `pending_from_grep_input(input, <project root from ctx, or None>)`.
- `Grep::description` gets one more sentence, exactly: `With [concept_search] enabled, a concept-shaped pattern also gets search_by_description hits in a second block.`

- [ ] **Step 1: Write the failing tests:**
  - `a_concept_grep_whose_search_fails_keeps_its_blocks_and_records_the_failure`: temp project, `enabled = true`, no index, `[embeddings] url = "http://127.0.0.1:9/v1"`; `Grep.call_content({"pattern":"route|forward|resume"})` inside a `CONCEPT_SINK` scope → the content blocks equal those of the same call with the switch off; the sink holds a `Decision` with `fired == true` and `outcome` `SearchError` or `NoHits`.
  - `a_literal_grep_records_not_concept`: `{"pattern":"CREATE TABLE"}` → sink holds `NotConcept`; content blocks identical to switch off.
  - `the_switch_is_read_from_the_pinned_project`: active project with `enabled = false`, pinned project (`workspace_override`) with `enabled = true` → decision `outcome != Off`.
  - `the_switch_defaults_to_off`: no `[concept_search]` section → a fired pattern records `Off`.
  - `project_config_parses_concept_search_enabled` in `src/config/project.rs` tests.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test concept` — expect FAIL.
- [ ] **Step 3: Implement**, and add `[concept_search]\nenabled = true` to this repository's `.codescout/project.toml`.
- [ ] **Step 4: Run** `scripts/with-slot.sh cargo test concept` and `scripts/with-slot.sh cargo test post_phase` and `scripts/with-slot.sh cargo test grep` — expect PASS. Then follow `src/prompts/README.md` for the description change (any pinned description test or slice cap it names).
- [ ] **Step 5: Commit** `feat(grep): attach search_by_description hits to a concept-shaped grep behind [concept_search] enabled` with the touched paths.

### Task 8: The `run_command` path

**Files:**
- Modify: `src/tools/run_command/mod.rs` (`concept_event`), `src/tools/core/types.rs` (the `RunCommand` branch of hit extraction)
- Test: `src/tools/run_command/tests.rs`

**Interfaces:**
- Consumes: `pending_from_command`, `hits_from_stdout`, `ctx.output_buffer.get(id) -> Option<BufferEntry>` (`stdout`, `exit_code`).
- Produces: `RunCommand::concept_event` returns `pending_from_command(input["command"], root)` and `None` when `run_in_background` is true. Hits for `Source::RunCommand`: when `val["output_id"]` is a string, the buffer entry's `stdout` and `exit_code`; otherwise `val["stdout"]` and `val["exit_code"]`; no stdout at all → `None`.

- [ ] **Step 1: Write the failing tests:**
  - `a_grep_command_records_a_concept_decision`: `run_command("grep -rn 'route|forward|resume' src")` in a temp project with the switch on → sink holds a `Decision` with `source == RunCommand`.
  - `a_buffered_grep_command_counts_hits_from_the_buffer`: a command whose output exceeds the inline limit (a generated file with 2000 matching lines) → `hits_in.lines == 2000`.
  - `a_non_grep_command_records_nothing`: `ls` → sink `None`.
  - `a_background_grep_records_nothing`: `run_in_background: true` → sink `None`.
- [ ] **Step 2: Run** `scripts/with-slot.sh cargo test run_command::tests::a_` filtered to these names — expect FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** — expect PASS.
- [ ] **Step 5: Commit** `feat(run_command): a grep or rg command takes the concept-search path` with the touched paths.

### Task 9: The live outcome mode, and integration

**Files:**
- Modify: the probe script (re-attach to its entry), the spec's Status line

**Interfaces:**
- Consumes: `concept_searches` joined to `tool_calls` by `tool_call_id`.
- Produces: `codescout py <script> live [--days 14] [--k 5]`: for each `outcome = 'attached'` row, the next K `tool_calls` rows of the same `cc_session_id` after its `tool_call_id`; **followed** when one of them names (in `input_json.path` or `input_json.file_path`) a file in `hits_json` that is not in `grep_files_json`. Prints attached count, followed count and rate, mean `attached_bytes`, outcome counts, and split by `source`.

- [ ] **Step 1: Extend `--self-test`** with a fixture of one attached row followed and one not followed; run it — expect `self-test ok`.
- [ ] **Step 2: Implement `live`**; run it on this repository — expect a report (counts may be zero this early; it must say so, not fail).
- [ ] **Step 3: Update the probe entry** (`codescout box quality/probes edit …` and re-attach) and set the spec's **Status** to `Implemented`.
- [ ] **Step 4: Run** `./scripts/gate.sh` — expect every stage to pass. Report any failure with its output.
- [ ] **Step 5: Commit** `feat(concept-search): live outcome mode of the probe` with the touched paths, then note in the horizon entry (`codescout box knowledge/horizon now …`) that the spec is implemented and that the follow-ups (retiring the other concept advice, the Harbor plugins arm A/B) are open.
