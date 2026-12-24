---
kind: entry
status: done
title: 'box after compaction: the first box call prints the 15-line core card before its answer, so a | head -15 showed only the card'
closed: 2026-12-24
created: 2026-12-20
entry_kind: friction
log:
- '2026-12-20 open created codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** 2026-12-20, right after a compaction. `workspace(post_compact=true)` answered `"ledger": "cleared"`, so the next box call was a first box call again (`first_box_call`, `src/cli/boxes/core.rs`). `codescout box find "default kind" 2>&1 | head -15` printed only the core card (`CARD`, 15 lines, put in front by `with_core`, `src/cli/boxes/mod.rs`); the results came after line 15 and were cut. The same call again printed the results. I first took it for a box find that answers with its help card.

**What I did:** read `first_box_call` and the card rule (context-map entry 2026-12-13-an-agent-reads-the-box-core-card-on-its-first-box-call-and-a); filed nothing as a bug.

**Worth keeping:** the first box call of a session, and the first after a compaction, starts with the card; do not cut its output with `head`, or read past the card.

## Closed

The work it describes has ended. Compaction no longer re-prints the card. (docs/boxes/context-engineering/context-map/2026-12-13-an-agent-reads-the-box-core-card-on-its-first-box-call-and-a.md:21,27 (af2854cfd))
