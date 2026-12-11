---
kind: entry
status: open
title: 'Review IL-1: did serving the source range halve symbols calls per session, or did sessions get shorter?'
created: 2026-12-11
entry_kind: decision
log:
- '2026-12-11 open created codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
status_since: 2026-12-11
---

**Trigger.** The IL-1 evaluation of 2026-12-11 crossed one threshold: the median daily `symbols` calls per session is 8.80, against 21.65 in the baseline of 2026-11-10 .. 2026-11-26 (a fall by more than half). The other IL-1 figures are as expected: `il1_read_overlaps_symbol` 0 (874), forced reads 0.1% (92.2%), highest daily bytes per source range read 4,607 (threshold 4.8 KB). Adoption is 100%. Figures: T-36 (`codescout/tool-usage-patterns`).

**Why the number is not yet a verdict.** Calls per session fell as well, from 218.3 to 99.0, and the new median of 150.9 is inside the 83 to 471 baseline spread. The share of `symbols` in all calls is almost unchanged (8.2% baseline, 7.8% now). Both come from totals; they do not show a per-session effect.

**Decision.** Review the change; do not revert it. IL-1 serves the range, and nothing in the figures shows it costs an agent a turn.

**The review** compares, per session, `symbols` calls with the calls that follow a source range read, before and after `f4d04ddac`, over sessions of similar length (for example, bucket by total calls). If `symbols` per session falls inside every bucket, a source range read now replaces a `symbols` call, and the question is whether that is a loss (the agent skips the symbol overview) or a gain (one call instead of two). If it falls only through shorter sessions, close this decision as no effect.

**Blind spots.** `usage.db` does not record why an agent chose a read over `symbols`. The baseline sessions of 2026-11-10 .. 2026-11-17 are very long (up to 471 calls per session) and may be a different working pattern, not a different tool.

**Revisit when:** the per-session comparison is run, or `symbols` per session stays below 10 for another 14 days with calls per session unchanged.
