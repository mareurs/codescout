---
kind: entry
status: open
title: 'Handover index: v2 architecture review, four subagent audits, and execution order'
created: 2026-12-04
entry_kind: note
log:
- '2026-12-04 open created codescout:anonymous'
status_since: 2026-12-04
---

**What happened or what I chose:** Completed a full architectural review of HEAD 19643905b backed by four read-only empirical audits (`usage.db` 284,765 calls, `.codescout/derived.db` 216.5 MB, `.codescout/call_edges.db` 10,146 rows, `docs/boxes/` 7 boxes / 39 collections / 1,563 entries, and all 644 `.rs` files in `src/`). Saved the full blueprint at `docs/reviews/2026-12-04-architecture-review-and-v2-blueprint.md` and synced `README.md`, `docs/TEAM-ONBOARDING.md`, and `.codescout/memories/architecture.md` to E8-4 and `src/server.rs:424-485`.

**Why it matters later:** Start the next session by reading `docs/reviews/2026-12-04-architecture-review-and-v2-blueprint.md` and running `codescout box carbon-migration list`. Recommended execution sequence:
1. Fix the two verified `$0` code-intel bugs (`src/lsp/client.rs` Socket `did_open` 48x IPC amplification + missing `init_completed_at`; `src/tools/symbol/call_edges/cache.rs` write-only `call_edges` + whole-project `call_edge_resolutions` wipe).
2. Finish E8-5 / E8-6 (delete `src/librarian/catalog/` and `src/cli/cutover.rs`) and add secondary indexes, `anchors`, and collection status classes to `.codescout/derived.db` to enable Box v2 (`codescout box context` + Leaf Boxes).
3. Extract `cs-core` (`RecoverableError`, `detect_worktree_info`, `TelemetrySink`, markdown section helpers) to sever `ast`/`symbol`/`retrieval`/`lsp` cycles, and feature-gate `library`, `migrate`, `observations`, `peer`, `legibility`, and `librarian`.
4. Run Stage 4b hard-task A/B eval (`bare` vs `--profile code-intel`), external `box` + S2 gate outside `codescout`, and cross-harness smoke (Claude Code, Antigravity CLI, Codex).
