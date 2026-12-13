---
kind: entry
status: open
title: Run the claude-patterns snapshot verb on a real Claude Code capture
created: 2026-12-13
entry_kind: residual
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
status_since: 2026-12-13
topics:
- context-engineering
---

**What:** `codescout box context-engineering/claude-patterns snapshot <capture>` (docs/boxes/context-engineering/claude-patterns/scripts/snapshot.py, commits 0d8404877 and 10a54b21f) has run only on a synthetic capture written by hand: one request with `Read` and `mcp__claude-artifacts__edit_version`. No real capture exists on this machine yet.

**Do:** start `~/agents/llm-proxy/scripts/capture_tool_schemas.py serve --dir <folder outside the repo>`, run one client through it with `--settings {"env":{"ANTHROPIC_BASE_URL":"http://localhost:8098"}}`, then run the verb on that folder. Read every `changed` verdict against the tool text before you act on it; on the synthetic capture the one `changed` came from text the capture left out.

**Known limit:** about 28 of the 35 entries quote tools that a headless client does not send, or guides and server instructions; for those the verb can only say `not seen`. An interactive client covers more.

**Done when:** one real capture has been checked and each `changed` entry is re-read or superseded.
