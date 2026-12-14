---
anchors:
- src/tools/grep.rs#Grep sha256:aa0c650976efb3833d59596080712c5c3c5a58e79f46438d089574b81493ce50
- src/tools/run_command/mod.rs#RunCommand sha256:69d6ad14eff442ee6e583b7b4db97d34b1c123178b341586d850cf7ba0b7bdde
- src/usage/db.rs#open_db sha256:edb68a407e35650f4a723ce9d9e86cd32ef0abac9abfeb64cb1cc3e05fb39714
- src/engines/mod.rs#POST_PHASE_BYPASSES sha256:34e8910b771557535d101312dce84db4df137df6c00b7210986b133f536e3172
---

# A concept-shaped grep gets semantic results attached, and every decision is recorded

**Date:** 2026-12-07
**Status:** Implemented
**Source:** horizon entry [[2026-12-06-a-concept-shaped-grep-gets-search-by-description-results]]
**Component:** a new `src/concept_search/` module, `src/tools/grep.rs`, `src/tools/run_command/mod.rs`, `src/usage/db.rs`,
`src/usage/` (a task-local sink), `.codescout/project.toml` (one key), a simulation probe in `quality/probes`

## Intent

An agent often greps for a concept, not for a known string (`route|forward|resume`, `-i retry backoff`).
grep answers such a search badly, and the agent rarely switches to `search_by_description` on its own:
in 14 days to 2026-12-07 this project's `usage.db` holds 15216 `grep` calls and 29
`search_by_description` calls. In the Harbor smoke the agent made 0 codescout calls and used only `Bash grep`.

So codescout detects a concept-shaped grep and attaches the top `search_by_description` hits to the grep answer,
with one line that says it did so. The operator's goal is **to measure how good this is and to calibrate it**.
So every detection decision is recorded in `usage.db` with its inputs and its result, and the detector is
calibrated first on recorded history by simulation.

## Goals

1. **One detector, in Rust, in the server**, used by every delivery path and by the simulation.
2. **Simulation on existing data** before anything is attached: precision and recall of the detector, per
   threshold and per floor score, against a behavioural label.
3. **Attachment on two server paths:** codescout's `grep` tool, and `run_command` when its command is a `grep` or
   `rg` invocation. With the companion mod active, a native `Grep` reaches the first and a native `Bash` grep
   reaches the second (see Constraints), so both are covered without a hook.
4. **A record per decision** in `usage.db`: fired or not, why, what was searched, what came back, how long it took.
5. **A live outcome measure:** whether the agent later opened a file that only the attachment named.

## Non-goals

- Changing `search_by_description` ranking, the index or the embedder.
- Detecting concept shape in `symbols`, `tree` or `read_file`.
- A learned model for the detector. A scored rule set comes first.
- Replacing the agent's grep result. The grep answer stays byte-identical; the attachment comes after it.
- A hook or CLI verb. Agents that reach neither MCP `grep` nor `run_command` (a harness with no companion) are not
  covered. Harbor reaches the feature through a new arm with the plugins on (decided by the operator, 2026-12-07).

## Anti-goals (failure even if it works)

- **Noise on a precise grep.** A literal search (`CREATE TABLE`, an error message, an identifier) that gets semantic hits
  costs tokens and trust. The buddy hint `_check_grep_for_concept` fired on `grep("CREATE TABLE")` on 2026-12-07;
  that class must not fire.
- **A blocked or slow grep.** A failed or slow search must never fail the grep or delay it past a fixed budget.
- **An unmeasured feature.** An attachment that leaves no row cannot be calibrated.
- **Two detectors.** A JS copy and a Rust copy would drift.
- **A cost to users who did not opt in.** Off by default; off means no search and no block.

## Constraints (verified 2026-12-07)

- `usage.db` `tool_calls` keeps `input_json` for every `grep` row (36303 of 36303 since 2026-11-07) and `output_json`
  for 33025. Rows carry `cc_session_id`, `agent_id`, `tool_use_id`. Retention is 30 days (`src/usage/db.rs`, the prune),
  which caps the simulation's `usage.db` source.
- Claude Code transcripts for this project (`~/.claude*/projects/-home-marius-work-claude-codescout/*.jsonl`, 839 files)
  hold 3766 native `Grep` calls, 1151 `Bash` commands that start with `grep`/`rg`, and 34321 codescout `grep` calls,
  plus every later `Read`/`read_file`/edit call. `codescout transcripts` already reads these files.
- **The companion mod redirects native calls** (`../claude-plugins/codescout-companion/hooks/register.ts`): a native
  `Grep` is answered by MCP `grep` (`register.ts:580`), and every native `Bash` by MCP `run_command` (`register.ts:750`),
  without calling `next`, so no later hook sees those calls. The mod joins every block of the reply, so a second block
  reaches the agent.
- **Harbor's current arms run with no plugins and no hooks** (harnesses box, Harbor smoke `README.md:44`,
  `run_arm.sh:21`). The operator adds an arm with code-intel plus plugins and hooks; that arm has the redirect.
- `Tool::call` returns one `Value`. A second content block needs an override of `call_content`
  (`src/tools/core/types.rs`), and an override must call `coordinator::run_post` or be listed in
  `POST_PHASE_BYPASSES` (`src/engines/mod.rs:306`, enforced by `post_phase_violations`).
- Post-phase engines are synchronous `fn` pointers, so the attachment cannot be an engine: the embedding call is async.
- The core `ToolContext` carries no `cc_session_id`, `agent_id` or `tool_use_id`; the usage recorder holds them
  (`src/usage/mod.rs`). `deliveries::DELIVERY_SINK` is the precedent for passing a per-call record from the tool to
  the recorder through a task-local.
- `open_db` created exactly `tool_calls` and `lsp_events` when this was written; as built it also creates `concept_searches`. Pinned by
  `analyze_usage_clear_step_names_exactly_the_tables_open_db_creates`. A new table updates that test and the
  analyze-usage skill's clear step.
- The semantic core is `Retriever::search_code` / `search_code_overlay` (`src/retrieval/search.rs`). The worktree
  handling sits in `src/tools/semantic/semantic_search.rs`.
- A new project has no index. The feature degrades to "not attached, recorded as `search_error`" with the error text.

## Approaches

Considered:

1. **MCP `grep` only.** Does not reach `Bash` grep.
2. **Companion hook only.** Reaches native calls in principle, but see below.
3. **Both, one Rust detector.** *Picked by the operator*, with simulation on existing data first.

Within 3, the delivery for `Bash` grep was weighed three ways:

- **3a. A door tool `codescout call search_by_description` called by a hook.** Rejected: the hook would decide when
  to call it, so the detector would live in JS too.
- **3b. A hook-only CLI verb that detects, searches, records and prints.** Rejected after the builder check: the mod
  answers native `Grep` and `Bash` itself and no later hook sees them, Harbor's arms run with no hooks, and a CLI
  process would pay `Agent` start-up and possibly a local model load per event.
- **3c. `run_command` recognises a `grep`/`rg` command, in the server.** *Chosen (my call, after the builder check).*
  One process, warm embedder, in-process recording, and the mod's redirect already routes native calls there.

## Design

### 1. The detector — `src/concept_search/detect.rs`

A pure function, no I/O:

```
detect(input: &GrepEvent) -> Verdict
GrepEvent { source, pattern, ignore_case, fixed_string, pipe_alternates, scope: Scope,
            hits: Option<GrepHits { lines, files }> }
Scope     { Project, Path(String), File(String), Glob, Buffer, Outside }
Verdict   { score: f32, vetoed: bool, signals: Vec<&'static str>, query: Option<String>, reason: &'static str }
```

`pipe_alternates`: a `|` in `pattern` separates alternatives. True for the MCP `grep`, `rg`, `grep -E`/`-P`,
`egrep` and several `-e` patterns (joined with `|`); false for plain `grep` (BRE, where a bare `|` is a literal)
and under `-F`/`fgrep`.

- **Signals** (each named and weighted; weights and threshold come out of the simulation): an alternation of plain
  words; several plain words with `-i`; a plain multi-word phrase; a zero-hit or a very large hit result.
  A "repeat of related words in the same session" signal is not in v1: it needs session state that `ToolContext`
  does not carry (adding a field touches every struct literal of the type). The probe reports how many wins sit in
  a run of related greps, which says whether v2 needs it.
- **Vetoes** (hard "not a concept", before scoring): regex metacharacters other than `|` between plain words;
  code tokens (`::`, `->`, `=>`, `__`, `(`); an identifier shape (camelCase, PascalCase, snake_case); an all-caps
  keyword phrase (`CREATE TABLE`); prose function words (quoted text); a string literal; a literal pipe
  (`literal_pipe`: a `|` where `pipe_alternates` is false, so the pattern is text to find, not a keyword list); a
  `File`, `Buffer`, `Glob` or `Outside` scope (my call: a grep that narrow has a specific intent, and the semantic index cannot follow a glob
  or a buffer).
- **`query`**: the pattern turned into words (`route|forward|resume` → `route forward resume`).
- **`DETECTOR_VERSION`**: a constant recorded with every row. It is 3: version 3 stopped scoring a literal `|`
  (`grep -F 'a|b'`, BRE `grep 'a|b'`) as an alternation.
- The buddy heuristic (`cs_heuristics.py::_check_grep_for_concept`) is the seed for the vetoes.

### 2. The attachment — `src/concept_search/attach.rs`

`attach(ctx, event) -> Attachment` runs `detect`. When it fires and the switch is on, it runs the semantic search
with `limit` 5, scoped to the grep's `Path` when it has one, with a hard timeout (my call: 1500 ms). It drops hits
below `FLOOR_SCORE` and hits whose file is already among the grep's hit files. The rendered block:

```
grep found 0 lines; this looks like a concept search, so search_by_description("route forward resume") adds:
  src/server/forward.rs:40-88  0.71
  …
```

The line count reads "1 line" when it is one. A hit without a line prints the path alone, with no `:start-end`; a
hit without a score (the default hybrid stack returns none) has no score column.

- A separate content block after the tool's own result. A `Tool` trait method `concept_event` (default `None`,
  implemented by `Grep` and `RunCommand`) captures the event before `call`; the default `call_content` runs the
  attachment after `call`, beside the async `doc_drift` lookup and before `run_post`, so no tool overrides
  `call_content`. The tool's own block is unchanged.
- No hit above the floor, a timeout, no index, an embedder error or the switch off: no block, and the row says which.
- A cold start must not lose the first fired grep. When the server starts with the switch on and serves
  `search_by_description`, a background task (`spawn_warm_up`, spawned after tool selection in both transports, never
  awaited) runs one throwaway search through `attach`, the same call the replay CLI makes before its stream. It takes
  an in-flight slot like a real search and is skipped when none is free (a skipped warm-up does not use up the
  once-per-project guard). It writes no `concept_searches` row and sends no notification. A failure (no index, an
  embedder error, the 1500 ms bound) is logged at debug level and is not retried. With the switch off it does
  nothing. A project activated after startup is not warmed.
- The search calls `SemanticSearch.call` in-process with `{query, limit, path}`, which reuses the worktree, archive
  and error handling of `search_by_description` without copying it.
- `FLOOR_SCORE` and the detector threshold are the two calibrated constants.

### 3. The `run_command` path

`run_command` builds a `GrepEvent` only when the command's first pipeline segment is a `grep` or `rg` invocation
(after `cd … &&` is ignored, my call: the common shape). The Rust side parses the flags that change the reading:
`-i`, `-F`, `-E`, `-e PAT`, `-r`/`-R`, and the path operands (→ `Scope`). Hit counts come from the command's output
lines and exit code (1 = no match). A command it cannot parse is not a grep event: no row.

### 4. The record — a new `usage.db` table `concept_searches`

One row per detector decision on both paths, fired or not, also when the switch is off:

| column | meaning |
|---|---|
| `id`, `called_at`, `tool_call_id` | as in `tool_calls`; the id of the call's `tool_calls` row (NULL for `replay`) |
| `source` | `mcp_grep`, `run_command` (a replay writes JSONL, never this table) |
| session ids | not copied: `tool_call_id` joins to the `tool_calls` row, which holds `cc_session_id`, `agent_id`, `tool_use_id` |
| `detector_version` | `DETECTOR_VERSION` |
| `pattern`, `query`, `scope` | the grep pattern; the derived query (NULL unless fired or a search ran); the scope kind |
| `score`, `fired`, `signals_json`, `reason` | the verdict |
| `grep_hit_lines`, `grep_hit_files`, `grep_files_json` | the grep's own result (files capped, my call: 50) |
| `outcome`, `error` | `not_concept`, `off`, `withheld`, `busy`, `attached`, `no_hits`, `timeout`, `search_error`; `withheld`: the server does not serve `search_by_description`; `busy`: two earlier searches still run, none was made; the error text of a `search_error` (it tells a missing index from an embedder failure) |
| `hits_json` | `[{path, start_line, end_line, score}]` of the attached hits |
| `attached_bytes`, `search_ms` | cost |

- The attachment puts its decision into a fifth task-local sink beside `DELIVERY_SINK` in
  `UsageRecorder::record_content`; `write_content` writes the row right after the `tool_calls` insert, with
  `tool_call_id = conn.last_insert_rowid()`, as `job_ends::row_written` does.
- A recording failure never fails the call.
- Retention: 30 days, pruned with `tool_calls` (my call).
- A row with `outcome = off` records what would have fired. That gives the control arm of an A/B its own fire rate.

### 5. The switch — off by default, opt-in

`.codescout/project.toml`:

```toml
[concept_search]
enabled = true   # default false
```

- Off (the default): the detector still runs (it is a pure function) and the row is written with `outcome = off`;
  no search runs and no block is added.
- On: as above. This project opts in from the start (operator, 2026-12-07); the Harbor plugins arm sets it in its
  task project.
- My call: a project setting rather than an environment variable, because it is durable per project and a Harbor arm
  already writes `.codescout/`.

### 6. The simulation — a probe

A probe in the `quality/probes` box (per `docs/PROBES.md`), two steps:

1. **Extract** grep events from `usage.db` `tool_calls` (`grep` rows, and `run_command` rows whose command is a grep)
   and from the transcripts (`Grep`, `Bash` grep/rg). Each event gets the grep's result and the next K calls of the
   same session (my call: K = 5). Deduplication (my calls):
   - A native `Grep` that the mod answered with MCP `grep` is one event: match the transcript call to the
     `tool_calls` row by session, pattern and time, and keep the MCP row.
   - A native call the guard refused is dropped: its next calls start with the agent's retry.
2. **Replay** through the detector and the attachment in a replay mode (`source` `replay`, output to JSONL or a
   scratch DB, never to the live `usage.db`), with the switch forced on. It runs the detector on every event and the
   search on every fired event plus a fixed random sample of non-fired events (my call: 500, seed recorded). The
   replay entry point lives in the Rust crate, so the probe calls the same `detect` and `attach`.

**Label.** An event is a **win** when a file that the agent read or edited in its next K calls is in the attached
hits and not in the grep's hit files. An event whose label files no longer exist at HEAD is dropped and counted.

**Report**, as a grid over detector threshold × `FLOOR_SCORE`: fired rate, precision (wins / fired), a recall
estimate from the non-fired sample, mean attached bytes, and the split by source. The operator picks both values.
The report states its blind spots: the index is today's, not the one at grep time; this project's sessions use
codescout heavily, unlike Harbor agents; a replay does not show whether an agent reads the attachment.

### 7. The live outcome measure

A second mode of the probe joins `concept_searches` rows with `outcome = attached` to the same session's later
`tool_calls`: **followed** when an attached-only file is opened within K calls. This is the number the simulation
cannot give.

## Order of work

1. Detector, replay entry point and simulation probe. Output: the calibration report. Nothing is attached.
2. The operator picks the threshold and `FLOOR_SCORE`. `concept_searches` table, switch, attachment in MCP `grep`.
3. The `run_command` path.
4. The live outcome mode of the probe. Then the Harbor plugins arm with the switch on.

## Left to the builder

- The exact signal list, as long as every signal is named in `signals_json` and versioned.
- Where the transcript extractor lives (Python next to the probe entry, or a mode of `codescout transcripts`).
- The replay entry point's shape (a hidden CLI subcommand or a test binary), as long as it calls the same `detect`
  and `attach`.

## Known limits

- In the MCP `grep` context mode, `total` counts the shown blocks (a bug fix made it so), so the `many_hits`
  signal undercounts there. Giving the detector the real match count needs a new result field.
- A buffer or outside-project grep is vetoed by its scope, so it never fires; the `attach` early return for those
  scopes only matters under `force_search`, and its `not_concept` outcome is accurate. Nothing to fix.

## Follow-ups

- Retire the other concept advice once step 2 ships, because two signals for one case is the second way the IRON LAW
  forbids: the buddy hint `_check_grep_for_concept`, the mod's Grep note "for a concept use
  search_by_description(query)" (`register.ts:612`), and the concept part of `suspicious-zero-hint`
  (`hooks/core/post-tool.mjs`). These live in other repositories.
- The Harbor A/B in the horizon entry, on the plugins arm: switch on against switch off.

## IRON LAW costs

- **A new mode:** one project key, `[concept_search] enabled`. Worth it because the operator wants opt-in until the
  external A/B validates the default.
- **Token economy:** the attachment adds about 1 to 2 KB per fired grep. That is why precision is the gate and why
  both constants come from data.
- **Simplicity:** one detector, one record table, one switch, no new CLI verb for agents.
