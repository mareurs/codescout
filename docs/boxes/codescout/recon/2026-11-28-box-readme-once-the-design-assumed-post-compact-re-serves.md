---
kind: entry
status: done
title: 'box-readme-once: the design assumed post_compact re-serves the CLI box ledger; it clears only the server''s'
closed: 2026-12-24
created: 2026-11-28
entry_kind: friction
log:
- '2026-11-28 open created codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The first draft of `docs/superpowers/specs/2026-11-28-box-readme-served-once-design.md` said "the ledger already forgets everything on `post_compact`". The code holds three different facts. (1) `first_box_call` (`src/cli/boxes/core.rs:264`) is the only code that touches `box-<id>`; that ledger is a file of its own. (2) The handler (`src/tools/config/mod.rs`, `post_compact` branch) clears only `ctx.guide_hints_emitted`, the server's ledger, so the core card is never re-served after a compaction today. (3) The handler cannot reach `box-<id>`: `GuideLedger.path` is private, `key()` gives the session id but nothing gives the hints directory, and `ToolContext` carries no hints directory (`server.rs:509` holds it in a local). The CLI finds it through `cli::call::guide_hints_dir()`; a test override (`ServerEnv.guide_hints_dir`) is invisible to the handler. A subagent shares its parent's session id (`mod.rs` test comment), `Session` has no agent id, and `call:box` rows have no `agent_id` (0 of 6287).

**What I did:** A builder-check subagent found items 1 and 3 of the above and the subagent gap; I verified each in the code and rewrote the design's constraints, the compaction step and the subagent paragraph. The design now says the handler needs the hints directory (a ledger accessor that loads a sibling file of the same directory is the smallest change; the builder decides).

**Worth keeping:** A premise of the form "the existing mechanism already does X" needs the call site read, not the mechanism's doc comment. Two ledgers with one name prefix are two files.

## Closed

The work it describes has ended. Compaction handling of the box ledger has landed and changed since. (docs/boxes/context-engineering/context-map/2026-12-13-an-agent-reads-the-box-core-card-on-its-first-box-call-and-a.md:27 (af2854cfd))
