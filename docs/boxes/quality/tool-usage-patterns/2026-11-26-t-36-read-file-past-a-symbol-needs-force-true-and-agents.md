---
kind: entry
status: open
title: 'T-36: read_file past a symbol needs force=true, and agents send force up front'
created: 2026-11-26
entry_kind: observation
log:
- '2026-11-26 open created codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
status_since: 2026-11-26
---

**Tool:** `read_file(path, start_line, end_line)` over a named symbol, refused by the IL-1 gate (`il1_read_overlaps_symbol`); override `force=true`.

**Session:** 056cf764-1d6d-4f1f-96af-91404e71612b, 2026-11-26. Instrument: `scripts/probe_ack_gates.py --all`.

**Verdict:** `debatable`. **Severity:** `medium`.

**Observed.** 1,901 refusals in 552 sessions (42.3 per 10,000). 42,919 `read_file` calls carried `force` up front, about 23 for each refusal. That figure is an upper bound: `force` on `read_file` has a second meaning that the probe does not separate. The refusal text names the symbol and the `symbols(include_body=true)` call, and ends with the override.

**Baseline 2026-11-26, before any change.** Scripts and output are in `files/2026-11-26-t-36-read-file-past-a-symbol-needs-force-true-and-agents/` of this collection. In `.codescout/usage.db`, 2026-11-10 to 2026-11-26: 164,824 calls, 16,259 source range reads, 92.2% of them with `force`, and 874 IL-1 refusals (5.4% of those reads). Over the whole history, 1,078 refusals; the next three calls were a forced re-read of the same path (36.1%), `symbols` on the same file (26.4%), another range of the same file (15.8%), other (21.7%). Where the asked range is known (197 cases), `symbols` returned fewer bytes than the range in 69%. A session averages 18 `symbols` calls and 218 calls. A source range read returns about 4 KB. The comparison after a change reads these per-day figures (`il1_baseline.py`), because a change that stops refusing leaves no refusal row. `output_bytes` is empty before 2026-11-11.

**Ideal.** Split the two meanings of `force` in the record, then measure again. If most of the 42,919 are the IL-1 override, the gate is a reflex and loses its purpose; if few are, the refusal works as a redirect and stays.

**Prompt gap.** Unknown until the split is measured.
