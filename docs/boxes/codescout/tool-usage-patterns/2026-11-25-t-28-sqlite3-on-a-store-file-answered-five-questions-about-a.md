---
kind: entry
status: open
title: 'T-28: `sqlite3` on a store file answered five questions about a store that was not live'
created: 2026-11-25
entry_kind: observation
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** T-28
**Tool:** run_command
**Verdict:** wrong-tool
**Summary:** Across one session, answered roughly five questions about 'the index' by querying .codescout/embeddings/codescout.db directly with sqlite3 — per-directory coverage, per-language max chunk size, chunk-to-vector holes, orphan count — where index(action='status') / index(action='verify') was the right instrument. On this host that file is a RETIRED store: CODESCOUT_VECTOR_BACKEND is unset, VectorBackend::resolve (src/retrieval/code_store.rs:247-262) defaults to Qdrant when server-stack is compiled in, CODESCOUT_QDRANT_URL is set and answering, and the file's mtime predated the session entirely. Live Qdrant vs codescout.db: 1611 vs 1593 distinct files, 47,647 vs 46,979 chunks, 6 vs 18 paths absent from disk. Ideal: ask the tool that owns the backend resolution — reach for a store file only after establishing which store is live, and then prefer the tool anyway because it cannot be wrong about its own substrate. index(action='verify') now exists for the coverage questions specifically (e5821fec). Severity: high. Status: open. Refs [[bug-fix-session-log:F-66]], [[reconnaissance-patterns:R-116]].
**Prompt gap:** No gate fired, for three independent reasons, and each is why this is a prompt observation rather than merely a mistake: (1) a bounded sqlite3 read is not IL-3-blocked, correctly — it is a cat-like producer, not an unbounded one piped to a trimmer; (2) every query succeeded and returned internally consistent numbers, so docs/PROBES.md rules 3 and 4 had nothing to catch on; (3) a positive control on the join (a deliberately-broken key returning all 46,979 rows) passed, which felt like verification — it verified the predicate, not the database. Candidate fix: have index(action='status') name the resolved backend in its envelope ('backend': 'qdrant' | 'sqlite-vec'), making the substrate visible at the exact moment someone is forming a belief about the index. Nothing in any prompt surface currently warns that .codescout/embeddings/*.db may belong to a backend that is not in use.
**Observed:** Answered ~5 questions about "the index" by running sqlite3 against .codescout/embeddings/codescout.db. That file is a RETIRED store on this host: CODESCOUT_VECTOR_BACKEND is unset, VectorBackend::resolve defaults to Qdrant under server-stack, and CODESCOUT_QDRANT_URL is set and answering. Every figure described a dead world (1593 files / 46979 chunks / 18 orphans vs the live 1611 / 47647 / 6).
**Ideal:** Ask the tool that resolves the backend. index(action="status") was already available and would have reported the live store; index(action="verify") now exists for the coverage questions specifically. Reach for a store FILE only after establishing which store is live, and prefer the tool that owns that resolution.
**Status:** open
**Severity:** high
**Refs:** [[bug-fix-session-log:F-66]], [[reconnaissance-patterns:R-116]]

### T-28 — `sqlite3` on a store file answered five questions about a store that was not live

**Tool:** `run_command` (`sqlite3 .codescout/embeddings/codescout.db`) where
`index(action="status")` / `index(action="verify")` was the right instrument.
**Verdict:** wrong-tool. **Severity:** high.

**Observed.** Across one session I answered roughly five questions about "the
index" by querying `.codescout/embeddings/codescout.db` directly: per-directory
coverage, per-language max chunk size, chunk↔vector holes, orphan count. On this
host that file is a **retired** store. `CODESCOUT_VECTOR_BACKEND` is unset,
`VectorBackend::resolve` (`src/retrieval/code_store.rs:247-262`) defaults to Qdrant
when `server-stack` is compiled in, and `CODESCOUT_QDRANT_URL` is set and
answering. The file's mtime predated the session entirely.

| | live tool (Qdrant) | `codescout.db` |
|---|---|---|
| distinct files | 1611 | 1593 |
| chunks | 47 647 | 46 979 |
| paths absent from disk | 6 | 18 |

**Ideal.** Ask the tool that *owns the backend resolution*.
`index(action="status")` was already available and reports the live store;
`index(action="verify")` now exists for the coverage questions specifically
(`e5821fec`). Reach for a store file only after establishing which store is live —
and then prefer the tool anyway, because it cannot be wrong about its own
substrate.

**Why no gate fired — the prompt gap.** Three independent reasons, and each one is
why this is a *prompt* observation rather than merely a mistake:

1. A bounded `sqlite3` read is not IL-3-blocked, correctly — it is a cat-like
   producer, not an unbounded one piped to a trimmer.
2. Every query succeeded and returned internally consistent numbers. No zero, no
   empty result, no error. [[a-truncated-read-is-a-floor-never-a-count-and-a-zero-is]] and [[a-predicate-supplied-from-memory-fails-silently-run-a]] both need something to
   catch on, and nothing was anomalous.
3. I ran a **positive control** on the join — a deliberately-broken key returned
   all 46 979 rows — and it passed, which felt like verification. It verified the
   predicate, not the database.

**Candidate fix.** Have `index(action="status")` name the resolved backend in its
envelope (`"backend": "qdrant" | "sqlite-vec"`). That makes the substrate visible
at the exact moment someone is forming a belief about the index, costs a handful of
bytes, and is the one signal that would have short-circuited all three reasons
above. Nothing in any prompt surface currently warns that
`.codescout/embeddings/*.db` may belong to a backend that is not in use.

**Status:** open.
**Refs:** `bug-fix-session-log:F-66`, `reconnaissance-patterns:R-116`.
