---
kind: entry
status: done
title: 'Inventory the 73 memory topics for P2 of the repo-memories ADR: size, reads, citers and target box of each'
closed: 2026-12-13
created: 2026-12-13
entry_kind: residual
log:
- '2026-12-13 open created codescout:e675389b-a59d-4cfa-ad5c-0a1c2e5c43c1'
- '2026-12-13 open -> done codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
source: 'architecture session 2026-12-13, operator: file it as a task for another session'
status_since: 2026-12-13
topics:
- memory-architecture
---

**Valid:** dated 2026-12-13

**Task:** List every topic under `.codescout/memories/` (73 on 2026-12-13, `.history/` excluded) with what a move into boxes needs to know. Read-only: it changes no surface and moves no topic. The operator asked on 2026-12-13 to file it and do it in another session.

**Why:** [[2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a]] rejected a move of all topics at once as a rewrite trap, because "the topics have users that no one has listed". This inventory is that list. It is useful whether S2 passes or not, and it does not wait for the S2 ruling (earliest 2026-12-22).

**For each topic, record:**
- Bytes, and whether it is over 8 KB (the `entry_cap` of `laws`).
- Reads in the last 30 days, from `.codescout/usage.db`: `select json_extract(input_json,'$.topic') t, count(*) from tool_calls where tool_name='memory' and json_extract(input_json,'$.action')='read' and called_at >= '<date>' group by 1`. Open the database as `./.codescout/usage.db`; `sqlite3` reads a path that starts with a dot as a command.
- Who cites it: other topics, box entries, `docs/`, `CLAUDE.md`, `src/` (the six names of `MEMORY_ROWS` in `src/map/mod.rs`, the prompts), and the hooks of `claude-plugins/codescout-companion`.
- Its sidecars: `.anchors.toml` (19 exist) and `.metadata.toml` (4 exist, 1 tracked).
- The target: a type and a box (`reference`, a `*-state` topic to its stream, `research/*` to a research ledger, as S3 says), or "stays", or "delete, never read".
- Whether its first line is an H1 title that can serve as the entry title (69 of 73 have one).

**Output:** one entry of kind `measurement` in `knowledge-log/memory-architecture-session-log`, with the table and the queries to re-run it. Then close this entry.

**Start here:** the amendment of 2026-12-13 in the ADR (P2), F-3 and F-4 of the session log, and the recon entry [[2026-12-13-memory-architecture-the-2026-12-13-adr-amendment-proposed-as]]. Run `codescout box recon lessons` before the first "exists" or "missing" claim.

## Closed

Done: the inventory is filed as 2026-12-13-inventory-of-the-73-memory-topics-for-p2-size-reads-citers in knowledge-log/memory-architecture-session-log (kind friction, because that box declares no measurement kind).
