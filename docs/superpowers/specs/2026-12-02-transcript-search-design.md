# Transcript search: one query by meaning across harness session transcripts

Date: 2026-12-02. Status: revised after the operator chose variant D (materialize turns as markdown, search with the existing index). Horizon entry: `knowledge/horizon` "Semantic search over Claude Code session transcripts" (2026-12-01).

## Intent and why

The operator wants to ask "where did we decide X, and did we later reverse it?" and get the answer from the transcripts of past sessions, in the operator's own words and the agent's.

Today the answer lives only in raw `.jsonl` files. `grep` over them is noisy: tool output repeats the same words, pasted content and system reminders fill the files, and `grep` has no ranking. The first user is the overseer (`/home/marius/work/claude/overseer`, `src/deviations/context.ts`), which must decide for each operator quote whether the decision was written down, applied, and later confirmed or reversed. Only a later turn of a session can answer the last step.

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
- `CodeVectorStore::query` filters only by project id, language and path. It has no time or speaker filter. Those two filters are applied after the query, on the parsed header of each hit, with `overfetch`.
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
- An MCP tool in v1: deferred, because every tool costs tool-surface budget. The CLI is enough for the overseer.

**Layout.** The directory is `~/.local/share/codescout/transcripts/` (`dirs::data_local_dir()`), mode 0700, with its own `.codescout/project.toml` (`name = "transcripts"`, the embedder model, `.meta/**` ignored).

- Text: `claude-code/<profile>/<project>/<session-id>.<NNNN>.md`. `<profile>` is the config directory name (`.claude`, `.claude-albert`). `<project>` is the project directory name under `projects/`. A segment holds up to 200 turns; only the last segment of a session changes.
- Metadata sidecar, not indexed: `.meta/claude-code/<profile>/<project>/<session-id>.json` with `harness`, `profile`, `project`, `session_id`, `cwd`, `git_branch`, `first_ts`, `last_ts`, `source_path`, `source_offset`, `turns`, `segments`. The offset is the number of source bytes already extracted, always at a line end.
- Turn in a segment: a header line `## <ISO time> <operator|agent> <uuid>` then the text. The header is the embedded context. Session id and profile are not in the text, so they add no noise to the vectors; they live in the path and the sidecar.

**Search.** `codescout transcripts search "<query>"` with `--project`, `--profile`, `--session`, `--speaker`, `--since`, `--until`, `--limit`. It calls `search_in` on the `code_chunks` collection with project id `transcripts`. `--project`, `--profile` and `--session` map to a path scope. `--speaker`, `--since` and `--until` filter the parsed header, with `overfetch`. Every hit in the JSON answer carries the fields in Goals, taken from the path, the header and the sidecar, with no flag.

**Extraction rules (tier 1).** Keep `user` records whose content is typed text and `assistant` text blocks. Drop sidechains, tool results, tool calls, attachments, API request records, `<system-reminder>`, `<pasted_content>`, `<local-command-*>` blocks and compact summaries. A turn with fewer than 20 characters after the strip is dropped. A uuid already written is skipped (resume and fork copies).

**Consequences:**
- Now easier: the overseer's question "was this confirmed or reversed after turn T" is one call with a time filter.
- Now harder: a text copy of private conversation on disk (same sensitivity as the originals); a first index of about 6 hours that runs as a background job.

**Change scenarios absorbed:**
- A new harness: one adapter function and its tests; the layout, the hit shape and the index stay unchanged.
- Tier 2 (tool calls): the adapter emits more turns with another speaker value; the rest stays unchanged.
- A better embedder: `codescout index --force` on the transcripts directory; the markdown stays.

**Revisit-when:** the gold-question check fails with the current embedder; a speaker or time filter returns too few hits because of `overfetch`; a second adapter lands (extract a trait then, not before).

**Confidence:** medium-high. Incremental indexing and search are verified on real data; the cost estimate rests on one profile and quality on one query.

## Verification

- A gold set of at least 20 questions, drafted by the builder from real operator turns in sessions the operator names, in Romanian and English. The operator approves the list once. Pass: the right turn is in the top 5 for at least 80% of the questions. If it fails, the builder stops and reports; comparing one text model is then in scope as a measurement, not a switch.
- Measure tier 1 share and speed on at least `~/.claude` (12.1 GB) before quoting the 6-hour figure.
- A test that a dropped block type never reaches a segment file, that a second `sync` on unchanged sources writes nothing, and that an appended source adds only the new turns.

## Privacy

- The directory is mode 0700. Excerpts are data; no code path executes or follows them.
- A hit returns the project, the profile and the cwd, so the caller can apply its own private-repository switch (the overseer's `summary.privatePrefixes`). The tool does not filter by privacy in v1.

## Left to the builder

- The exact module names under `src/transcripts/`, kept close to the layout above.
- The `--since` and `--until` formats (ISO date and ISO time, as `git log` accepts).
- The `overfetch` factor for the speaker and time filters.
- Whether `sync` runs the index in the same process or prints the command to run.
