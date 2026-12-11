---
kind: entry
status: recorded
title: 'T-36: read_file past a symbol needs force=true, and agents send force up front'
closed: 2026-12-11
created: 2026-11-26
entry_kind: observation
log:
- '2026-11-26 open created codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
- '2026-12-11 open -> recorded codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
status_since: 2026-12-11
---

**Tool:** `read_file(path, start_line, end_line)` over a named symbol, refused by the IL-1 gate (`il1_read_overlaps_symbol`); override `force=true`.

**Session:** 056cf764-1d6d-4f1f-96af-91404e71612b, 2026-11-26. Instrument: `docs/boxes/quality/probes/files/2026-11-26-which-guards-hold-refuse-or-redirect-a-call-and-in-which/probe_ack_gates.py --all` (the attached probe).

**Verdict:** `debatable`. **Severity:** `medium`.

**Observed.** 1,901 refusals in 552 sessions (42.3 per 10,000). 42,919 `read_file` calls carried `force` up front, about 23 for each refusal. That figure is an upper bound: `force` on `read_file` has a second meaning that the probe does not separate. The refusal text names the symbol and the `symbols(include_body=true)` call, and ends with the override.

**Baseline 2026-11-26, before any change.** Scripts and output are in `files/2026-11-26-t-36-read-file-past-a-symbol-needs-force-true-and-agents/` of this collection. In `.codescout/usage.db`, 2026-11-10 to 2026-11-26: 164,824 calls, 16,259 source range reads, 92.2% of them with `force`, and 874 IL-1 refusals (5.4% of those reads). Over the whole history, 1,078 refusals; the next three calls were a forced re-read of the same path (36.1%), `symbols` on the same file (26.4%), another range of the same file (15.8%), other (21.7%). Where the asked range is known (197 cases), `symbols` returned fewer bytes than the range in 69%. A session averages 18 `symbols` calls and 218 calls. A source range read returns about 4 KB. The comparison after a change reads these per-day figures (`il1_baseline.py`), because a change that stops refusing leaves no refusal row. `output_bytes` is empty before 2026-11-11.

**Change merged 2026-11-26** as `f4d04ddac` (patch-id `aea8a185fbceb484c16c62c6486b754fcf22e194`, `git show f4d04ddac | git patch-id --stable`) with the manual fix `39c4d67ee`, on `experiments`: a source range is served and nothing is added to the answer. The evaluation is scheduled as [[2026-11-26-evaluate-il-1-serving-the-range-14-days-of-source-range]] in `runtime/runtime` (`blocked`, `revisit_by` 2026-12-11); it checks first that the binaries in use include the change, because sessions run different ones. Run with `files/2026-11-26-t-36-read-file-past-a-symbol-needs-force-true-and-agents/il1_baseline.py` against the baseline of 2026-11-10 to 2026-11-26 in the same folder. Review the change if the median daily bytes per source range read is above 4.8 KB (the highest baseline day, 2026-11-16) or if `symbols` calls per session fall by half. The daily spread of calls per session in the baseline is 83 to 471, so only a median outside that range counts.

**Evaluation 2026-12-11** (`il1_baseline.py` from 2026-11-27; 2026-12-11 is a partial day). Adoption: 15,829 `read_file` calls, all from binaries that include `f4d04ddac`. `il1_read_overlaps_symbol`: 0 (baseline 874); forced reads 0.1% (baseline 92.2%). Bytes per source range read: highest daily value 4,607, below the 4.8 KB threshold. **Threshold crossed:** the median daily `symbols` calls per session is 8.80, against 21.65 in the baseline (41%, a fall by more than half). Weakening context: calls per session fell as well (218.3 to 99.0; the new median 150.9 is inside the 83 to 471 baseline spread), and the share of `symbols` in all calls is nearly unchanged (8.2% baseline, 7.8% now, from totals). The totals cannot say whether the change caused the fall. The review is filed as a decision in `runtime/runtime`.

**Ideal.** Split the two meanings of `force` in the record, then measure again. If most of the 42,919 are the IL-1 override, the gate is a reflex and loses its purpose; if few are, the refusal works as a redirect and stays.

**Prompt gap.** Unknown until the split is measured.

## Closed

IL-1 serves the range with no refusals (il1_read_overlaps_symbol 0, baseline 874) and no byte regression (highest day 4,607 B). Symbols per call fell about a quarter (7.28 to 5.53 per 100 calls, claude-code); range reads rose. The day-level threshold was a session-mix artefact. Review: runtime/runtime 2026-12-11-review-il-1-did-serving-the-source-range-halve-symbols-calls.
