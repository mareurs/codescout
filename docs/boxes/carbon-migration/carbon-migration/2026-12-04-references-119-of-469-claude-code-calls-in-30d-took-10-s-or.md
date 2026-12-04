---
kind: entry
status: open
title: 'references: 119 of 469 claude-code calls in 30d took 10 s or more'
created: 2026-12-04
entry_kind: bug
log:
- '2026-12-04 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
status_since: 2026-12-04
---

**What happened or what I chose:** The 2026-12-04 validation of the architecture review recomputed its `references` latency figure from `.codescout/usage.db` (30d to 2026-12-04, `latency_ms >= 10000`). The review gives `159 / 1,098` (`14.5%`), but that total mixes five clients: `claude-code` `119 / 469` (`25.4%`), `timing` benchmark `23 / 453`, no client name `12 / 161`, `probe` `3 / 13`, `codex-mcp-client` `2 / 2`. The benchmark rows hide the real-session rate.

**Why it matters later:** For a real session, one `references` call in four takes 10 s or more, and `references` has about 19 times the `claude-code` calls of `call_graph` (`469` vs `25`). It is the first code-intel latency target of this stream. The review's split of the tail (`FIRST_CALL_SETTLE_WAIT` 45 s, the 30 s request timeout, the call-hierarchy cross-check) was not checked; check it against `src/tools/symbol/references.rs` before a fix.
