# Transcript search: one query by meaning across harness session transcripts

Date: 2026-12-02. Status: draft for approval. Horizon entry: `knowledge/horizon` "Semantic search over Claude Code session transcripts" (2026-12-01).

## Intent and why

The operator wants to ask "where did we decide X, and did we later reverse it?" and get the answer from the transcripts of past sessions, in the operator's own words and the agent's.

Today the answer lives only in raw `.jsonl` files. `grep` over them is noisy: the corpus has tool output that repeats the same words, pasted content and system reminders, and `grep` has no ranking. The first user is the overseer (`/home/marius/work/claude/overseer`, `src/deviations/context.ts`), which must decide for each operator quote whether the decision was written down, applied, and later confirmed or reversed. Only a later turn of a session can answer the last step.

The operator chose: the whole conversation, the operator's turns and the agent's turns. Claude Code first, with other harnesses kept in mind as a concept.

## Goals

- One call returns the answer: the top N hits, each with harness, session id, record uuid, timestamp, speaker (`operator` or `agent`), project, a short excerpt and the lines around it.
- Filters by project (the `cwd` of the session), time range and speaker.
- Incremental: transcripts only grow, so a run indexes only the new bytes.
- The first adapter reads Claude Code (`~/.claude*/projects/*/*.jsonl`, all five profiles). The shape of a hit does not mention Claude Code, so a Codex or OpenCode adapter adds no new hit shape.

## Non-goals

- No replacement for the session watcher in `knowledge/horizon` (it reads live sessions). This is the lookup both it and the overseer call.
- Tool calls and tool results are out of v1 (tier 2, see Measurements).
- No Codex or OpenCode adapter in v1.
- No MCP tool in v1.

## Anti-goals (a failure even if it works)

- A second embedding stack next to the one in `src/retrieval`.
- A tool that follows instructions found in a transcript. A transcript is data. The tool returns excerpts and never acts on them.
- A first index that nobody can resume after an interruption.

## Constraints (verified)

- The embedder is `CodeRankEmbed` by project config (`.codescout/project.toml`). It is a code-oriented model. A Romanian query still ranked the right turns first in the spike.
- `RetrievalClient` (`src/retrieval/client.rs`) holds a `code_store`, an `embedder` and a `reranker`, and its stats calls take a `collection` and a `project_id`. `src/retrieval/artifact.rs` shows the pattern for a separate collection: a fixed UUIDv5 namespace and a point id derived from a stable id.
- `src/retrieval/sync.rs` (4045 lines) is the project file sync. A transcript has no project root and no git tree, so it must not go through that sync.
- No module in `src/` reads transcripts today.
- Not verified: how a new collection is registered for both backends (`qdrant`, and the local `sqlite_code_store.rs`). The builder must read `client.rs`, `qdrant.rs` and `sqlite_code_store.rs` before the plan.

## Measurements (spike, 2026-12-02, throwaway)

Source: profile `~/.claude-albert`, 84 files, 432 MB of `.jsonl`.

| Content | Size | Share |
|---|---|---|
| Operator and agent text | about 11 MB | 2.6% |
| Tool calls and tool results | about 37 MB | 8.6% |
| Attachments, API request blobs, system records | about 380 MB | 88.8% |

- Spike: the operator and agent text of that profile, 12 MB in 83 session files, produced 19,620 chunks. `codescout index` embedded them in 312 s (about 63 chunks per second, batch size 8).
- All five profiles hold 31.8 GB of `.jsonl`. If text is 2.6% everywhere, it is about 0.8 GB, and the first full index takes about 6 hours at the measured speed. Only albert was measured.
- Quality: one Romanian query ranked the operator's opening turn and the agent's summary first. Hit 3 was off-topic (another project). One query is not evidence. See Verification.

The spike code (`extract.py`, the temporary project) lives in the scratchpad and is not part of the repository.

## Approaches

| | A. Native feature | B. Separate script | C. Spike, then A |
|---|---|---|---|
| Embedder | the existing stack | a second stack | the existing stack |
| Cost | Rust code and the gate | none | one spike, then A |
| Risk | unknown embedding cost | two stacks to keep | the spike result can say "stop" |

**Picked: C, then A** (operator, 2026-12-02). The spike is done. It shows the cost is real but bearable and the quality is plausible, so A goes ahead behind a gold-question check.

## Decision

**Decision:** A new `transcripts` source in codescout: an adapter turns a harness transcript into plain turns, and a collection `transcripts` in the existing retrieval stack stores the embedded chunks. The surface is one CLI verb group, `codescout transcripts index|search`.

**Context:** The data is machine-wide, not per project. It is large, append-only, and 89% of its bytes are not conversation. The existing stack embeds well and already ranks by fusion of dense and sparse scores.

**Alternatives considered:**
- Script B: rejected, because it adds a second embedding stack (Iron Law: one method per job).
- Route transcripts through the project file sync: rejected, because the sync assumes a project root and a git tree.
- An MCP tool in v1: deferred, because every tool costs tool-surface budget. The overseer can call the CLI through `codescout call`.

**Shape:**
- `Turn { harness, session_id, uuid, timestamp, speaker, project, cwd, text }` is the only record that crosses the adapter boundary.
- Adapter v1 is one function for Claude Code. It is not a trait. A trait appears when the second adapter (Codex, 148 sessions in `~/.codex/sessions`) lands, because one implementor is not a boundary.
- Tier 1 keeps `user` turns whose content is typed text, and `assistant` text blocks. It drops sidechains, tool results, attachments, API request records, `<system-reminder>`, `<pasted_content>` and `<local-command-*>` blocks, and compact summaries.
- A chunk carries its turn header (time, speaker, uuid prefix) so every chunk is a hit by itself. A long turn splits by the existing chunk target, with the header repeated.
- Point id: UUIDv5 over `(harness, uuid, chunk_no)` in a fixed namespace, as `artifact.rs` does. The session id is not in the id: a resumed or forked session copies earlier turns into a new file under a new session id (measured: 154 of 250,242 uuids in `~/.claude-sdd`, none in `~/.claude-albert`). Re-indexing a turn, or meeting its copy, overwrites the same point. Dedup is by id; the payload keeps the session of the last write.
- Incremental state: a small file in the data directory maps each transcript path to `(size, byte offset)`. A file that is now smaller than its offset is re-read from the start.
- Discovery: a list of roots in config, default the five `~/.claude*/projects` directories.

**Consequences:**
- Now easier: the overseer's step "was this confirmed or reversed after turn T" is one call with a time filter.
- Now harder: one more collection to migrate when the embedder changes; a first index of about 6 hours that must be resumable.

**Change scenarios absorbed:**
- A new harness: one adapter function plus its tests; the hit shape and the collection stay unchanged.
- Tier 2 (tool calls): the adapter emits more turns with `speaker = tool`; the collection stays unchanged.
- A better embedder: rebuild the one collection; the state file is reused.

**Revisit-when:** the gold-question check fails with the current embedder; the first full index takes more than 12 hours; a second adapter lands (extract the trait then).

**Confidence:** medium. The cost estimate rests on one profile, and quality rests on one query.

## Calls made after the builder check (the author's calls, open to correction)

1. **Embedder.** The `transcripts` collection records its own model and dimension. The command reads them from a user-level config, not from `.codescout/project.toml`. A mismatch with the stored collection refuses with the rebuild remedy, as `guard_index_dim` does for projects.
2. **Lines around a hit.** Each point carries `turn_seq`, the turn's order inside its session file. Context is fetched from the index by `turn_seq` plus or minus 1. The tool never re-reads the `.jsonl`, so a moved or deleted transcript does not break a hit.
3. **Filters.** Payload fields: `project` (the session `cwd`), `ts` (epoch seconds, an integer), `speaker`, `harness`. Step 0 of the plan reads `qdrant.rs` and `sqlite_code_store.rs` and states whether both backends filter on custom payload fields. If one does not, extending it is a budgeted task, not a surprise.
4. **Resume granularity.** The offset in the state file moves after each flush batch (the existing `flush_batch`), and only up to the last complete newline, so a line that a live session is still writing is read again next run.
5. **Embedded text.** A chunk embeds the speaker and the text (`operator: ...`). The timestamp and uuid prefix stay in the payload and in the displayed excerpt.
6. **Writers.** The collection has its own lock file, so a 6-hour transcript index does not block project indexing. Step 0 also reads `index_lock.rs` to confirm.
7. **Gold set (agreed by the operator, 2026-12-02).** The builder drafts at least 20 questions from real operator turns in sessions the operator names, in Romanian and English. The operator approves the list once. If fewer than 80% land in the top 5, the builder stops and reports; comparing one text model is then in scope as a measurement, not a switch.

## Verification (the builder runs it before the plan)

- A gold set of at least 20 questions with a known right turn each, written from real sessions in at least two languages (Romanian, English). The check passes when the right turn is in the top 5 for at least 80% of the questions. Record the result, and compare `CodeRankEmbed` with one text model if it fails.
- Measure tier 1 share and speed on at least one more profile (`~/.claude` is the largest, 12.1 GB), before quoting the 6-hour figure.
- A test that a chunk from a dropped block type (system reminder, pasted content, sidechain) never reaches the index.
- A test that re-running `index` on unchanged files adds zero points, and on an appended file adds only the new turns.

## Privacy

- A hit returns the `project` and `cwd`, so the caller can apply its own private-repository switch (the overseer's `summary.privatePrefixes`). The tool itself does not filter by privacy in v1.
- Excerpts are data. No code path executes or follows them.

## Left to the builder

- The exact CLI flags (`--project`, `--since`, `--until`, `--speaker`, `--limit`), kept close to `codescout box find` and `git log` habits.
- The data directory and the collection registration for both backends.
- The chunk target for conversation text (the spike used the code default, 1200).
- Whether `index` runs as a background job with a progress line, as `codescout index` does.
