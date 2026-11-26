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

**Ideal.** Split the two meanings of `force` in the record, then measure again. If most of the 42,919 are the IL-1 override, the gate is a reflex and loses its purpose; if few are, the refusal works as a redirect and stays.

**Prompt gap.** Unknown until the split is measured.
