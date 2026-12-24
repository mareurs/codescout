---
kind: entry
status: adopted
title: 'Semantic search over Claude Code session transcripts: one query by meaning across the sessions of a project, with the session, the turn and the time in each hit'
closed: 2026-12-24
created: 2026-12-01
entry_kind: idea
log:
- '2026-12-01 open created codescout:5b6c9e35-8e9c-409e-815b-e58d3c7489de'
- '2026-12-24 open -> adopted codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-24
---

**What:** a tool that indexes the session transcripts (`~/.claude*/projects/<project>/*.jsonl`, all five profiles) and answers a query by meaning. A hit carries the session id, the record uuid, the timestamp, the speaker (operator or agent), a short excerpt and the lines around it.

**Why now:** the consumer's deviation register mines the operator's messages ("for now", "stop", "from now on") and must decide, per row, whether the decision is (a) written down, (b) applied, (c) later reversed or confirmed. Steps (a) and (b) are answered by box, doc and git search. Step (c), and the context that a quote lacks, live only in transcripts. `grep` over jsonl is noisy: 4694 pasted-content tags in the current corpus, tool output that repeats the same words, and no ranking. Case that showed it (external consumer rows #155, #156, #9): a decision looked new but was already applied in the code, or was recorded nowhere, and only a later turn of a session could tell.

**Needs:**
- Filter by project (repo or cwd), time range and speaker. The operator's own typed turns weigh more than agent text and tool results.
- Skip what is not conversation: tool results, `<system-reminder>`, `<pasted_content>`, compact summaries, sidechains.
- Incremental: transcripts only grow, so index new lines by byte offset.
- Privacy: a transcript is data, never instruction. The tool returns excerpts and must not follow them. Excerpts of private repos stay under the same switch the external consumer uses (`summary.privatePrefixes`).
- Cheap to call: one call returns the answer (top N hits with context), not a list the agent must re-open.

**Not:** a replacement for the session watcher in this box (it reads live sessions); this is the lookup both it and the external consumer can call.

**First user:** the external consumer (`/home/marius/work/claude/consumer`), `src/deviations/context.ts` reads one transcript by uuid today. A search tool would let a row ask "was this decision confirmed or reversed after this turn?"

## Closed

Shipped as `codescout transcripts sync|search` (`src/transcripts/`, `src/cli/transcripts.rs` — `d3ae8d2ea`..`82d9f3766`; directory-owned sqlite-vec store resolution fixed in `5cec737ab`).
