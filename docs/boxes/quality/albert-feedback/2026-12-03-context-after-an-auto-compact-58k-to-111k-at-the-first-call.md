---
kind: entry
status: open
title: 'Context after an auto compact: 58k to 111k at the first call, set by the skills and tools the session used before'
build: codescout 0.15.0, codescout-companion 1.26.3
created: 2026-12-03
entry_kind: perf
log:
- '2026-12-03 open created codescout:ac6164ed-b82f-4654-b54f-c7be11efa875'
severity: low
status_since: 2026-12-03
surface: Claude Code auto compact re-injection
---

**Did:** Read the session transcripts of the last 48 hours (17 sessions in 3 repositories, 5 profiles). Took `compact_boundary.compactMetadata.postTokens` and the `usage` (input + cache read + cache creation) of the first main-chain assistant call after each boundary. Then compared the rows that follow two boundaries.

**Expected:** The first call after a compact is near `postTokens` plus a fixed prefix (system, tools, CLAUDE.md).

**Got:** The first call after a compact is 43k to 59k tokens above `postTokens` (median per repository; one outlier session, with 58 of the 70 codescout compacts, dominates the codescout median) and varies by session:
- Fresh session start: median 58k (codescout, claude-plugins, backend-kotlin); one client repository with a large CLAUDE.md starts at 101k.
- First call after a compact: claude-plugins median 71k (9 compacts); codescout median 99k (70 compacts, 12 sessions); per session 58k to 122k.
- One pair of compacts in one profile, same repository: 111k against 58k. The 111k side re-injected 6 invoked skills (87 KB) against 2 (25 KB), 4 re-attached files (28 KB) against none, 32 tool definitions in the request shape against 3, and a `deferred_tools_delta` of 122 names (14 KB) against none. The kept message tail was also larger (221 KB of message blobs against 118 KB), and it overlaps the items above.

**Repro:** Python over the jsonl rows: `type == "system"`, `subtype == "compact_boundary"`, then group the rows before the next main-chain assistant call by `attachment.type`. It happens on every compact; the size depends on the skills invoked and tools loaded earlier in the session.

**Evidence:** The sender kept the scripts and the output; the transcripts stay with the sender. Bytes are not tokens: the conversion (about 4 bytes per token for prose, about 3 for schemas) is an estimate, and no component was measured in tokens.

**Cost:** A long session that used many skills starts each new context window at 95k to 120k tokens, before any new work.

**Known?** no. Not a defect in the re-injection: the documentation (read through a research agent, not verified by the sender) states a cap of 5k tokens per skill and 25k in total.

**Idea:** `postTokens` seems to exclude the static prefix (system, tools, CLAUDE.md), because the gap to the first call is 43k to 59k in every repository. This is a deduction from the numbers, not a fact read in the documentation. If it is so, say it in the documentation of `compactMetadata`.
