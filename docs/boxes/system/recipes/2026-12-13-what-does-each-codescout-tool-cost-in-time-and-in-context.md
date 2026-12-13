---
kind: entry
status: open
title: What does each codescout tool cost in time and in context, per tool and per mode?
created: 2026-12-13
entry_kind: recipe
last_run: 2026-12-13
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
question: What does each codescout tool cost in time and in context, per tool and per mode?
reads: usage-db
status_since: 2026-12-13
---

**Question:** what each codescout tool costs in wall time and in context bytes, per tool and per mode, in real Claude Code sessions.

**Run:** from the repository root, `python3 docs/boxes/system/recipes/files/2026-12-13-what-does-each-codescout-tool-cost-in-time-and-in-context/tool-cost.py [--client claude-code] [--days 30] [--min-rows 30]`. About 2 s on 193103 rows.

**Reads:** `tool_calls` of `.codescout/usage.db`, read-only (`mode=ro`). The window is the N days before the newest row, not before the clock. Modes come from `input_json`: `symbols` (name search or overview; on a file, a directory, a glob or no path; with or without body: split by where it searches, because the body flag alone mixes them), `get_guide` (topic), `workspace` and `librarian` (action), `references` (first call of a session or a later one). The default client is `claude-code`; the `timing`, `door` and probe clients would mix benchmarks into the real-session rates.

**Blind spot:** `latency_ms` excludes the write-lock wait, the recorder work and MCP transport. `output_bytes` is the text the caller received, so a buffered result counts as its envelope. `run_command` time is the command's own (builds, tests). usage.db keeps 30 days, so a longer window is a floor. The first `references` call of a session stands in for a cold language server; the server's state is not recorded.

**Positive control:** on 2026-12-13 `references`, `claude-code`, `latency_ms >= 10000`, before 2026-12-04 gave 113 of 445 (25.4%), the same share as [[2026-12-08-references-119-of-469-claude-code-calls-in-30d-took-10-s-or]] (119 of 469 on a window 4 days longer that retention has since swept).

**Last result (2026-12-13, window 2026-11-13 11:23 .. 2026-12-13 11:23 UTC, 193103 rows):** by time, `references` p90 20024 ms with 24.6% of calls at 10 s or more; `librarian reindex` p90 84468 ms (14 rows); a `symbols` name search without a body p90 8448 ms against 2078 ms with a body. That last pair is a mix effect, found the same day: on a file path the two modes are equal (p90 362 and 366 ms); a search under a directory or with no path is the slow one, and no-body calls go there more often (33% against 12%). See [[2026-12-13-a-symbols-name-search-under-a-directory-path-asks]] and [[2026-12-13-the-8-s-workspace-symbol-budget-fix-of-95e240ad522e54b8]]. By context, the `get_guide` topics `librarian`, `iron-laws-detail`, `progressive-disclosure` and `tracker-conventions` send 16-28 KB at p50, `workspace status` 13575 bytes. The full tables are in [[2026-12-13-a-costly-codescout-tool-states-its-cost-next-to-its-benefit]].
