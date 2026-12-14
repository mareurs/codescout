---
kind: entry
status: dropped
title: 'Friction Measurement: Measured friction rates — the 2026-08-20 replication of TU-7, with a base rate'
closed: 2026-12-14
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

Ground truth: 840 matched errors = 74.5% of the 30-day error corpus, transcript-joined by
exact `(tool_name, input_json)` equality. Base friction rate **27.0%** (label = retry of the
same mistake, or ≥3 calls to recover, or no recovery within 25 calls — the pass's own
construct; absolute rates move with the threshold, ordering does not).

- **Iron-Law gates are the healthiest errors AND the highest-volume.** `il2_structural_edit`
  0.16x lift, `il3_shell_on_source` 0.50x, `il1_read_overlaps_symbol` 0.68x,
  `il3_pipe_to_trimmer` 0.71x — all **below** base rate. Median calls-to-recovery corpus-wide
  is **1**. (TU-7 reached the same conclusion on recovery/repeat; this adds the base rate.)
- **`err_family IS NULL` is the high-friction bucket** — 53.2%, **1.97x lift**.
- IL violations concentrate **75-88% in dispatched subagents**, which never receive the
  parent's injected guides. Dispatch-briefing problem (Iron Law 6), not a `source.md` slice
  problem.
- Note TU-7's own contrast still holds and is sharper than volume: `write_scope_denied` had
  the corpus's **highest** immediate-repeat rate (26%) on only 42 hits, versus
  `il3_pipe_to_trimmer` at 3% on 262 — the difference being a message that names a concrete
  corrective action.

**Part of:** [[friction-measurement-instruments-measured-rates-and-what-not]]

## Closed

Archived 2026-12-14 at the operator's word. A dated replication (2026-08-20) of TU-7; the same finding is in 2026-11-25-t-25-il-3-refusals-are-42-of-all-tool-errors-and-the-error of codescout/tool-usage-patterns (12% of this text matches it). New evidence opens a new dated document, as the text itself says.
