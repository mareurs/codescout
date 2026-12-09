---
kind: entry
status: done
title: 'Handover index: v2 architecture review, four subagent audits, and execution order'
closed: 2026-12-08
created: 2026-12-04
entry_kind: note
log:
- '2026-12-04 open created codescout:anonymous'
- '2026-12-08 open -> done codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
status_since: 2026-12-08
---

**What happened or what I chose:** Completed a full architectural review of HEAD 19643905b backed by four read-only empirical audits (`usage.db` 284,765 calls, `.codescout/derived.db` 216.5 MB, `.codescout/call_edges.db` 10,146 rows, `docs/boxes/` 7 boxes / 39 collections / 1,563 entries, and all 644 `.rs` files in `src/`). Saved the full blueprint at `docs/reviews/2026-12-04-architecture-review-and-v2-blueprint.md` and synced `README.md`, `docs/TEAM-ONBOARDING.md`, and `.codescout/memories/architecture.md` to E8-4 and `src/server.rs:424-485`.

**Why it matters later:** Start the next session by reading `docs/reviews/2026-12-04-architecture-review-and-v2-blueprint.md` and running `codescout box carbon-migration list`. Recommended execution sequence:
1. Code-intel latency, corrected by the 2026-12-04 validation (see the entries): first the `references` tail (`119` of `469` `claude-code` calls took `>= 10 s`), then measure the Socket `did_open` resend before a fix. The `init_completed_at` item and the `call_edge_resolutions` wipe are design choices, not bugs; removing the dead `call_edges` table is low-priority cleanup.
2. Finish E8-5 / E8-6 (delete `src/librarian/catalog/` and `src/cli/cutover.rs`) and add secondary indexes, `anchors`, and collection status classes to `.codescout/derived.db` to enable Box v2 (`codescout box context` + Leaf Boxes).
3. Extract `cs-core` (`RecoverableError`, `detect_worktree_info`, `TelemetrySink`, markdown section helpers) to sever `ast`/`symbol`/`retrieval`/`lsp` cycles, and feature-gate `library`, `migrate`, `observations`, `peer`, `legibility`, and `librarian`.
4. Run Stage 4b hard-task A/B eval (`bare` vs `--profile code-intel`), external `box` + S2 gate outside `codescout`, and cross-harness smoke (Claude Code, Antigravity CLI, Codex).

**Revised order 2026-12-05 (operator-accepted decisions):** Step 2's deletion of `src/librarian/catalog/` already landed (`e6b8d3df1`, after this entry's HEAD); `src/cli/cutover.rs` is E8-6 of the artifact-identity stream. Steps 3 and 4 swap: first the module moves ([[2026-12-05-move-the-misplaced-concepts-to-leaf-modules-inside-the-one]]) and a `--profile code-intel` registration filter, then the evals, then a crate split along the line the evals confirm ([[2026-12-05-v2-order-answer-the-product-question-with-a-code-intel]]). Box v2 read surfaces go through the `--json` contract ([[2026-12-05-the-box-boundary-is-the-versioned-json-contract-not-a-crate]]). Step 1, code-intel latency, runs in parallel.
