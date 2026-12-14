---
kind: entry
status: dropped
title: 'Friction Measurement: Before/after comparison — not yet possible, and what it would take'
closed: 2026-12-14
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

Use `scripts/friction-probe.py --split-at "<UTC>" --clean-only`. On a 2026-08-18 22:30
cutoff: adjusted effect **0.86pp** against **±0.40pp** Poisson noise (**2.15σ**), needing
**~8,071 clean calls per arm** for 80% power against **1,740** available — **4.6× more
data**. Re-run when that closes; do not quote the delta before then.

Three confounds must be handled every time, and a fourth is unhandled:

1. **Workload mix** — across that cutoff `run_command` went 34.8% → 48.9% of calls while
   `symbols`/`edit_code`/`read_file`/`grep` all fell. Per-tool rates span 0.31% (`grep`) to
   6.91% (`edit_code`), so the aggregate moves with no behaviour change. Handled by direct
   standardisation; `mix_coverage` flags an extrapolating adjustment.
2. **Build identity** — `codescout_sha` is per call and builds run *concurrently*, so a time
   split mixes builds and a build split mixes time. `codescout_dirty` went **4% → 22%**;
   `--clean-only` drops those.
3. **Reconnects** — the 24h window held **15 builds across 23 processes**. "After" is not
   one condition; the probe says so on every run.
4. **UNHANDLED — mix confounding is fractal.** `read_markdown` looked 2.4× worse after the
   cutoff with its error *composition* unchanged (`librarian_managed_artifact` 68% before,
   67% after) — the within-tool workload moved. The unit that would fix it is
   (tool × target-kind), which needs `friction_target`, NULL on 96.6% of rows. A third
   independent argument for that bug.

**Part of:** [[friction-measurement-instruments-measured-rates-and-what-not]]

## Closed

Archived 2026-12-14 at the operator's word. The probe entry how-often-do-agents-err-or-repeat-a-call-and-how-do-they in quality/probes now has a Compare mode (before and after a cutoff, mix-adjusted, with a power line); this section, from 2026-08-18, says the comparison is not yet possible. The probe entry was read for that, not compared line by line.
