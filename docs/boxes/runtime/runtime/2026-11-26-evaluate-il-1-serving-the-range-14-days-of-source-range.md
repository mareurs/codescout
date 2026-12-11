---
kind: entry
status: done
title: 'Evaluate IL-1 serving the range: 14 days of source range reads after f4d04ddac'
closed: 2026-12-11
created: 2026-11-26
entry_kind: measurement
log:
- '2026-11-26 blocked created codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
- '2026-12-11 blocked -> done codescout:22d18c64-6c1b-4f9f-89ef-29efcb9a43bd'
status_since: 2026-12-11
topics:
- tool-usage
- read_file
---

**Waits on:** 14 full days of `usage.db` rows after the merge of `f4d04ddac` (2026-11-26) into `experiments`, from binaries that include it. Evaluate on 2026-12-11 (`revisit_by`). Spec: `docs/superpowers/specs/2026-11-26-il1-serve-the-range-design.md`. Baseline and scripts: `files/2026-11-26-t-36-read-file-past-a-symbol-needs-force-true-and-agents/` of `codescout/tool-usage-patterns`.

**Step 1, adoption, before any comparison.** Sessions run different binaries: on 2026-11-26 one of four `codescout_sha` values in the last rows included the change (25 calls) and the others did not (621, 119 and 533 calls). Count calls per `codescout_sha` since 2026-11-27 and test each with `git merge-base --is-ancestor f4d04ddac <sha>`. A refusal of family `il1_read_overlaps_symbol` after the merge can only come from a binary that lacks the change, so its count against the source range reads is a second reading of adoption. If fewer than 80% of the source range reads come from binaries that include it, move `revisit_by` out one week (`codescout box runtime/runtime edit <entry> '{"fields":{"revisit_by":"<date>"}}'`) and stop. The window starts on the first full day after most sessions run the new binary, not on the merge day.

**Step 2, compare.** `python3 -I <T-36 folder>/il1_baseline.py .codescout/usage.db 2026-11-27`, then read it against `il1_baseline_2026-11-26.txt` in the same folder. Blind spot: the script groups by day, not by binary, so it mixes both regimes until adoption is near complete. Read: source range reads per day, bytes per read, `symbols` calls per session, calls per session. Review the change if the median daily bytes per source range read is above 4.8 KB (the highest day of the baseline) or `symbols` calls per session fall by half. The daily spread of calls per session in the baseline is 83 to 471: only a median outside it counts. Ignore 2026-12-11, a partial day.

**Step 3, sanity.** `python3 docs/boxes/quality/probes/files/2026-11-26-which-guards-hold-refuse-or-redirect-a-call-and-in-which/probe_ack_gates.py --all --split-at 2026-11-27` must show `il1-read-symbol` SILENT or near zero per 10,000 calls. A gate that still fires says which share of sessions has not moved to the new binary.

**Done when:** the numbers are written in T-36 (`codescout box codescout/tool-usage-patterns edit <T-36> ...`), T-36 is closed `recorded` with the verdict, and this entry is closed `done` with the figures. If a threshold is crossed, file a decision here that names the review.

## Closed

Measured 2026-12-11. Adoption 100% (15,829 read_file calls). il1_read_overlaps_symbol 0 (baseline 874); forced reads 0.1% (baseline 92.2%); highest daily bytes per source range read 4,607 (< 4.8 KB). Threshold crossed: median symbols per session 8.80 vs 21.65 (fell by more than half), while calls per session fell too (218.3 to 99.0). Figures in T-36 (left open). Review filed as a decision in this box.
