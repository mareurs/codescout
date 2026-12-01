---
kind: entry
status: done
title: Seven readers of usage.db would count call:doc rows as MCP calls; four are fixed, three and the scope label stay open
closed: 2026-11-21
created: 2026-11-19
entry_kind: finding
log:
- '2026-11-19 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-11-21 open -> done codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
status_since: 2026-11-21
---

The audit of every reader of `tool_calls`, after `codescout call doc` began to write `call:doc` rows (plan 2026-11-18-door-records-usage, landed on experiments at `455ec3f7c`), covered 29 table rows: the plan's reader files, those found by a second case-insensitive grep, and the consumers of `query_stats`. Full table and method: `docs/research/2026-11-19-door-usage-usage-db-reader-audit.md`.

**Counts by class.** (a) unaffected 17; (b) shows `call:doc` as its own row 3 (`query_stats`, `recent_errors`, `probe_tool_surface.py`); (c) must change 7 (the `analyze-usage` row is mixed and counted here); 2 in none of these: `src/legibility/mod.rs` `recorder_lane` merges door rows by `friction_target` (judged intended, open) and `scripts/post-index-change-stage-log.sh` is affected and open (a policy question).

**Fixed, each with a test that failed first (4 of the 7 class (c) rows):** `doctor://tool-usage` prune candidates, `scripts/friction-probe.py` (by-client, split arms, error runs), `docs/boxes/quality/probes/files/2026-11-26-which-usage-db-base-rates-repeat-reads-and-zero-match-greps/probe-predicate-candidates.py` (base rates), `scripts/measure-deep-agent-baseline.py` (summary, sequence proxy and calibration over a caller-chosen window).

**Open class (c).** `analyze-usage` query A (total calls, error %, distinct sessions; the only copy of that skill is this repository's `.claude/skills/analyze-usage/SKILL.md`); the dashboard header total; the wording of `RECORDER_SCOPE` ("codescout MCP calls only", pinned in 7 places and printed by `doctor://tool-usage` and the dashboard; bug file `docs/issues/archive/2026-11-19-recorder-scope-says-mcp-calls-only-beside-totals-that-include-door-rows.md`); and the headline rows and session count of `.codescout/scripts/residuals/measure-usage.py` (the file is owned by session 305b2f32 and its door section waits for it; the plan's Task 3 steps 1 to 4). `scripts/post-index-change-stage-log.sh` finds the writer of a staged file by `tool_name = 'doc'`, so a door `doc update` or `delete` is not attributed to its session while a door `create` or `move` is, by accident: decide whether a door write should be attributed (`IN ('doc','call:doc')`); the file-provenance script also has no rule for `codescout call doc`.

**Method and what it cannot see.** Python and shell readers were run against a scratch `usage.db` holding one real `call:doc` row (made by the built binary) and six hand-written rows; Rust readers were read, plus the named tests, not run against the scratch database. Not searched: hidden directories other than `.codescout/scripts`, `.codescout/measurements` and `.claude/skills`, and the `claude-plugins` repository, where `buddy/skills/codescout-pika/sql/queries.sql` lines 154 to 185 count errors per `err_family` over all tools and will mix in door errors; the companion hooks there that read `usage.db` (`tests/hooks-discrimination.sh` builds fixtures for such hooks); other repositories' scripts that open this project's `usage.db`; `~/.codescout` and other profiles' databases.
