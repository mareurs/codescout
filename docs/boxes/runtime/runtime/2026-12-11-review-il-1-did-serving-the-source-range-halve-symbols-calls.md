---
kind: entry
status: done
title: 'Review IL-1: did serving the source range halve symbols calls per session, or did sessions get shorter?'
closed: 2026-12-11
created: 2026-12-11
entry_kind: decision
log:
- '2026-12-11 open created codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
- '2026-12-11 open -> done codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
status_since: 2026-12-11
---

**Trigger.** The IL-1 evaluation of 2026-12-11 crossed one threshold: the median daily `symbols` calls per session is 8.80, against 21.65 in the baseline of 2026-11-10 .. 2026-11-26 (a fall by more than half). The other IL-1 figures are as expected: `il1_read_overlaps_symbol` 0 (874), forced reads 0.1% (92.2%), highest daily bytes per source range read 4,607 (threshold 4.8 KB). Adoption is 100%. Figures: T-36 (`codescout/tool-usage-patterns`).

**Why the number is not yet a verdict.** Calls per session fell as well, from 218.3 to 99.0, and the new median of 150.9 is inside the 83 to 471 baseline spread. The share of `symbols` in all calls is almost unchanged (8.2% baseline, 7.8% now). Both come from totals; they do not show a per-session effect.

**Decision.** Review the change; do not revert it. IL-1 serves the range, and nothing in the figures shows it costs an agent a turn.

**The review** compares, per session, `symbols` calls with the calls that follow a source range read, before and after `f4d04ddac`, over sessions of similar length (for example, bucket by total calls). If `symbols` per session falls inside every bucket, a source range read now replaces a `symbols` call, and the question is whether that is a loss (the agent skips the symbol overview) or a gain (one call instead of two). If it falls only through shorter sessions, close this decision as no effect.

**Blind spots.** `usage.db` does not record why an agent chose a read over `symbols`. The baseline sessions of 2026-11-10 .. 2026-11-17 are very long (up to 471 calls per session) and may be a different working pattern, not a different tool.

**Revisit when:** the per-session comparison is run, or `symbols` per session stays below 10 for another 14 days with calls per session unchanged.

**Result of the per-session comparison, 2026-12-11** (`il1_per_session.py` in the T-36 folder; session = `session_id` as in `il1_baseline.py`; regime per session by `git merge-base --is-ancestor f4d04ddac <codescout_sha>`; old = 455 sessions 2026-11-11 .. 11-26, new = 545 sessions 2026-11-26 .. 12-11; `client_name = 'claude-code'` only).
- **The halving is mostly a change in the mix of sessions.** Median calls per session fell from 84 to 7, because the new window holds 338 sessions of under 20 calls (197 started on 2026-12-01), against 131 in the old one. Median `symbols` per session fell from 3.0 to 1.0 with it.
- **A second confound, removed by the filter.** The client `timing` (106 sessions, 1,929 calls, 75% `symbols`) exists only after the change, and `codex-mcp-client` has a different symbols share (18.2 per 100 calls before, 10.6 after). Over all clients the share looks flat (8.09 to 7.84 per 100 calls); for `claude-code` it is 7.28 to 5.53.
- **Within comparable length, `symbols` per 100 calls is lower by 22 to 44% in sessions of 50 or more calls**, and source range reads per 100 calls are higher in sessions of 100 or more calls (7.52 to 8.31, 7.33 to 11.45, 12.80 to 15.15):

| calls per session | sessions old / new | `symbols` per 100 calls old / new | range reads per 100 calls old / new |
|---|---|---|---|
| 50-99 | 60 / 44 | 4.75 / 3.12 | 5.77 / 5.10 |
| 100-199 | 73 / 42 | 6.97 / 3.88 | 7.52 / 8.31 |
| 200-399 | 59 / 21 | 6.62 / 5.18 | 7.33 / 11.45 |
| 400 or more | 74 / 40 | 7.64 / 5.59 | 12.80 / 15.15 |

**Reading.** The threshold "symbols per session fall by half" is crossed by the day-level median but not by the per-call share; the real fall is about a quarter. The direction fits a part of the symbols calls being replaced by a range read, which IL-1 makes cheaper. The data cannot show that IL-1 is the cause: 3.5 weeks separate the windows, and the model, the task mix and other changes moved too. It cannot show whether the agent lost a symbol overview it needed. Limits: the 400-or-more bucket has 40 new sessions; `session_id` is one MCP connection, not one conversation; the "old" regime starts 2026-11-11.

**Proposed closure (the operator decides):** no revert and no further change; close this decision as reviewed, close T-36 `recorded` with the verdict "IL-1 serves the range with no refusals and no byte regression; symbols per call fell about a quarter, range reads rose; the day-level threshold was a session-mix artefact".

## Closed

Reviewed 2026-12-11 (per-session comparison, claude-code only). No revert, no change. The day-level halving of symbols per session was a session-mix artefact (median calls per session 84 to 7) plus the timing client; symbols per 100 calls fell about a quarter (7.28 to 5.53) and range reads rose in sessions of 100+ calls. Figures in this entry and T-36.
