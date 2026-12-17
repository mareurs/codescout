# Transcript search: one query by meaning across harness session transcripts

Date: 2026-12-02. Status: revised after the operator chose variant D (materialize turns as markdown, search with the existing index). Horizon entry: `knowledge/horizon` "Semantic search over Claude Code session transcripts" (2026-12-01).

## Intent and why

The operator wants to ask "where did we decide X, and did we later reverse it?" and get the answer from the transcripts of past sessions, in the operator's own words and the agent's.

Today the answer lives only in raw `.jsonl` files. `grep` over them is noisy: tool output repeats the same words, pasted content and system reminders fill the files, and `grep` has no ranking. The first user is the external consumer (`/home/marius/work/claude/consumer`, `src/deviations/context.ts`), which must decide for each operator quote whether the decision was written down, applied, and later confirmed or reversed. Only a later turn of a session can answer the last step.

The operator chose: the whole conversation, the operator's turns and the agent's turns. Claude Code first, other harnesses kept in mind. Every hit carries its session id and its profile, always, with no parameter to ask for them.

## Goals

- One call returns the answer: the top N hits. Every hit carries: harness, profile, project, session id, record uuid, timestamp, speaker (`operator` or `agent`), file, line range and the excerpt. The caller never needs a second call to learn where a hit comes from.
- Filters: project, profile, session, speaker, time range.
- Lines around a hit: the hit's file and line range are real, so the caller reads the neighbours with `read_file`.
- Incremental: a transcript only grows, so a run extracts and embeds only what is new.
- The first adapter reads Claude Code (`~/.claude*/projects/*/*.jsonl`, five profiles). The shape of a hit does not name Claude Code, so a Codex or OpenCode adapter adds no new hit shape.

## Non-goals

- No replacement for the session watcher in `knowledge/horizon` (it reads live sessions).
- Tool calls and tool results are out of v1 (tier 2).
- No Codex or OpenCode adapter in v1.
- No MCP tool in v1.
- No new vector collection and no new backend code.

## Anti-goals (a failure even if it works)

- A second embedding stack next to the one in `src/retrieval`.
- A tool that follows instructions found in a transcript. A transcript is data.
- A first index that nobody can resume after an interruption.
- Metadata that the caller must request by a flag.

## Constraints (verified)

- `codescout index` is incremental at chunk level. Verified 2026-12-02: one turn appended to a 5.2 MB markdown file added exactly 1 chunk in 421 ms.
- `RetrievalClient::search_in(collection, project_id, overlay, query, SearchOpts)` is generic over the collection. `SearchOpts` has `limit`, `overfetch`, `path` (a scope prefix) and `exclude_paths`. `Hit` carries `chunk_id`, `file_path`, `start_line`, `end_line`, `content`, `score`.
- `CodeVectorStore::query` filters only by project id, language and path, and a query that carries a `path` runs an exact scan with one vec0 lookup per row (measured: 58.6 s over 215,618 chunks, warm). Without a `path` it uses the vec0 nearest-neighbour search, whose `k` is at most 4096 (measured: 0.65 s). So `search` never passes a `path`: every filter is applied after the query, to the nearest K chunks.
- `codescout call` reaches only `doc` and `librarian`. Semantic search has no CLI door, so a new verb builds `RetrievalClient::from_env(Some(&dir))` itself, as `Commands::Index` in `src/main.rs` does.
- The embedder is `CodeRankEmbed` by project config. A Romanian query ranked the right turns first in the spike.
- No module in `src/` reads transcripts today.

## Measurements (spike, 2026-12-02, throwaway)

Source: profile `~/.claude-albert`, 84 files, 432 MB of `.jsonl`.

| Content | Size | Share |
|---|---|---|
| Operator and agent text | about 11 MB | 2.6% |
| Tool calls and tool results | about 37 MB | 8.6% |
| Attachments, API request blobs, system records | about 380 MB | 88.8% |

- 12 MB of operator and agent text in 83 session files produced 19,620 chunks. `codescout index` embedded them in 312 s (about 63 chunks per second).
- All five profiles hold 31.8 GB of `.jsonl`. If text is 2.6% everywhere, it is about 0.8 GB and the first index takes about 6 hours. Only albert was measured.
- Duplicates: a resumed or forked session copies earlier turns into a new file. In `~/.claude-sdd`, 154 of 250,242 uuids appear in two files with different session ids. In `~/.claude-albert`, none do.
- Quality: one Romanian query ranked the operator's opening turn and the agent's summary first; hit 3 was off-topic. One query is not evidence (see Verification).

## Results (2026-12-02, the built feature on the real data)

- First full run, all five profiles: 1,515 sources processed and 1,651 skipped as automated runs (project names starting `-tmp-` or containing `--cache-`); 165,532 turns, 215,618 chunks, 34 minutes (extraction about 9 minutes, indexing 1,481 s, about 146 chunks per second); the database is 996 MB. The text is about 97 MB, not the 0.8 GB the spike's extrapolation gave: tier 1 is about 0.3% of the 31.8 GB of `.jsonl`.
- A second `sync` took 12 s: 86 new turns (live sessions kept writing), 121 new chunks.
- One query: 1.06 s (embed 83 ms, vector search 651 ms); with `--profile`, 2.05 s. A first version that passed a `path` took 59 s.
- Gold questions (22, drafted by the controller from real operator turns, 13 Romanian and 9 English; the list is kept local): top 5 = 19/22 (86%), MRR 0.82, the same three misses on the 9,759-chunk index of one profile and on the full index. The questions share vocabulary with their target turns, so 86% is an upper estimate. The retrieval is dense only (sqlite-vec backend, the sparse leg is skipped).

The spike code lives in the scratchpad and is not part of the repository.

## Approaches

| | A. New collection | B. Separate script | D. Materialize markdown, existing index |
|---|---|---|---|
| Retrieval code | new collection, new payload, backend work for filters | none, second stack | none |
| Embedder | existing | second stack | existing |
| Resume and incremental | state file with byte offsets | own | the index, already idempotent |
| Lines around a hit | `turn_seq` plus a neighbour fetch | own | the file and its line range |
| Cost | Rust code in two backends | two stacks to keep | a text copy on disk (about 0.8 GB), an extractor |

**Picked: D** (operator, 2026-12-02), after the spike showed the existing index handles the load and the incremental case.

## Decision

**Decision:** An extractor turns each harness transcript into markdown segment files in one directory, which is a normal codescout project. The existing index embeds them. `codescout transcripts sync|search` is the surface.

**Context:** The data is machine-wide, large, append-only, and 89% of its bytes are not conversation. The existing stack already embeds well, ranks by fusion of dense and sparse scores, and updates by chunk.

**Alternatives considered:**
- A, a new collection: rejected, because it needs new store code and filters in two backends for what a markdown file already carries.
- B, a script with its own database: rejected, because it adds a second embedding stack.
- An MCP tool in v1: deferred, because every tool costs tool-surface budget. The CLI is enough for the external consumer.

**Layout.** The directory is `~/.local/share/codescout/transcripts/` (`dirs::data_local_dir()`), mode 0700, with its own `.codescout/project.toml` (`name = "transcripts"`, the embedder model, `.meta/**` ignored).

- Text: `claude-code/<profile>/<project>/<session-id>.<NNNN>.md`. `<profile>` is the config directory name (`.claude`, `.claude-albert`). `<project>` is the project directory name under `projects/`. A segment holds up to 200 turns; only the last segment of a session changes.
- Metadata sidecar, not indexed: `.meta/claude-code/<profile>/<project>/<session-id>.json` with `harness`, `profile`, `project`, `session_id`, `cwd`, `git_branch`, `first_ts`, `last_ts`, `source_path`, `source_offset`, `turns`, `segments`. The offset is the number of source bytes already extracted, always at a line end.
- Turn in a segment: a header line `## <ISO time> <operator|agent> <uuid>` then the text. The header is the embedded context. Session id and profile are not in the text, so they add no noise to the vectors; they live in the path and the sidecar.

**Search.** `codescout transcripts search "<query>"` with `--project`, `--profile`, `--session`, `--speaker`, `--since`, `--until`, `--limit`. It calls `search_in` on the `code_chunks` collection with project id `transcripts`. It never passes a `path`. `--profile` (exact config directory name), `--project` (substring of the project directory name), `--session` (prefix of the session id), `--speaker`, `--since` and `--until` are all applied to the nearest K chunks, K being `limit * 5` without a filter and 4096 (the vec0 ceiling) with one. A filter that leaves fewer than `limit` hits makes the note say how many chunks were examined. Every hit in the JSON answer carries the fields in Goals, taken from the path, the header and the sidecar, with no flag.

**Extraction rules (tier 1).** Keep `user` records typed by a human (`origin.kind == "human"` when the field exists; older records fall back to the text heuristics) and `assistant` text blocks. Drop sidechains, tool results, tool calls, attachments, API request records, `<system-reminder>`, `<pasted_content>`, `<local-command-*>` blocks, compact summaries, meta and API-error records, and records whose uuid or timestamp is too short to form a header. A turn with fewer than 20 characters after the strip is dropped. A uuid already written is skipped (resume and fork copies). Sessions of automated runs are skipped by default: a project directory name that starts with `-tmp-` or contains `--cache-` (the working directory was under /tmp or a .cache directory); `--all` or an explicit `--project` includes them.

**Surface (the contract a consumer integrates against).**
- `codescout transcripts sync [--profile NAME] [--project TEXT] [--session PREFIX] [--all] [--no-index]` prints one JSON object `{"extracted": {sources, turns_written, skipped_lines, skipped_sources, rebuilt, excluded_sources}, "index": "<report>" | null}`. If the index step fails after the extraction succeeded, it prints the same object with `"index": null` and an `"error"` string, and exits 1. A second `sync` while one runs is refused at once (`another sync is running`, exit 1).
- `codescout transcripts search "<query>" [--project TEXT] [--profile NAME] [--session PREFIX] [--speaker operator|agent] [--since T] [--until T] [--limit N]` prints one JSON object `{"hits": [...]}` plus a `"note"` string only when the result is short or degraded. A hit carries `harness`, `profile`, `project`, `session_id`, `uuid8`, `timestamp` (UTC, ends in `Z`), `speaker`, `cwd` (the session's last working directory), `file` (an absolute path; `start_line` and `end_line` are 1-based lines of that file), `excerpt` (at most 800 characters) and `score`. `--speaker` accepts `operator|user|human` and `agent|assistant`. Time bounds are UTC: `YYYY-MM-DD`, `YYYY-MM-DDTHH:MM` or `YYYY-MM-DDTHH:MM:SS`, with a space allowed for `T` and an optional `Z`; other forms are refused with the accepted list. A directory that was never synced is not an error: `{"hits":[],"note":"no transcript index at <dir>: run `codescout transcripts sync`"}`, exit 0. A reader that closes the pipe early is not a failure.
- Environment: `CODESCOUT_TRANSCRIPTS_DIR` overrides the output directory (default `<data dir>/codescout/transcripts`); `CODESCOUT_TRANSCRIPTS_ROOTS` is a path list of `projects` directories that overrides the default roots (every `~/.claude` and `~/.claude-*` that has a `projects` directory).

**Consequences:**
- Now easier: the consumer's question "was this confirmed or reversed after turn T" is one call with a time filter.
- Now harder: a text copy of private conversation on disk (same sensitivity as the originals); a first index that took 34 minutes on the real data and runs as a background job.

**Change scenarios absorbed:**
- A new harness: one adapter function and its tests; the layout, the hit shape and the index stay unchanged.
- Tier 2 (tool calls): the adapter emits more turns with another speaker value; the rest stays unchanged.
- A better embedder: `codescout index --force` on the transcripts directory; the markdown stays.

**Revisit-when:** the gold-question check fails with the current embedder; a filter returns too few hits because it applies only to the nearest 4096 chunks (then fix the store's path-scoped scan or add a metadata filter to the vec0 table); a second adapter lands (extract a trait then, not before).

**Confidence:** medium-high. Extraction, incremental indexing, search and resume after an interrupted index are verified on real data; quality rests on 22 questions written by the controller (an upper estimate).

## Verification

- A gold set of at least 20 questions, drafted by the builder from real operator turns in sessions the operator names, in Romanian and English. The operator approves the list once. Pass: the right turn is in the top 5 for at least 80% of the questions. If it fails, the builder stops and reports; comparing one text model is then in scope as a measurement, not a switch.
- Measure tier 1 share and speed on at least `~/.claude` (12.1 GB) before quoting the 6-hour figure.
- A test that a dropped block type never reaches a segment file, that a second `sync` on unchanged sources writes nothing, and that an appended source adds only the new turns.

## Privacy

- The directory is mode 0700. Excerpts are data; no code path executes or follows them. `sync` and `search` always use the sqlite-vec store inside the directory, whatever `CODESCOUT_VECTOR_BACKEND` selects for other projects (`RetrievalClient::from_env_on` with `VectorBackend::SqliteVec`). With `CODESCOUT_SQLITE_DIR` set, chunk text is stored there instead.
- `sync` never removes segments, so a transcript that Claude Code later deletes stays in the copy.
- A hit returns the project, the profile and the cwd, so the caller can apply its own private-repository switch (the consumer's `summary.privatePrefixes`). The tool does not filter by privacy in v1.

## Left to the builder

- The exact module names under `src/transcripts/`, kept close to the layout above.
- The `--since` and `--until` formats (ISO date and ISO time, as `git log` accepts).
- Whether `sync` runs the index in the same process or prints the command to run.
