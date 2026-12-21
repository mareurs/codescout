---
kind: entry
status: in-force
title: 'A predicate supplied from memory fails silently: run a positive control'
anchors:
- docs/boxes/runtime/probes/readme.md sha256:376ad91d6a0a43ee879b145f3a633fe318b56a67560896620305fbf81f1caf1b
created: 2026-11-26
entry_kind: law
log:
- '2026-11-26 in-force created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
- '2026-11-26 in-force confirmed codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
revisit_by: 2027-02-25
status_since: 2026-12-21
---

**The predicate you supplied from memory is the one that fails silently — run a
positive control.** [[calibrate-against-a-known-good-instrument-on-the-overlap]], [[name-what-the-predicate-literally-counts-then-compare-that]] and [[a-truncated-read-is-a-floor-never-a-count-and-a-zero-is]] are about reading output someone else produced. This one
is about the instrument you just wrote: a path, a pattern, a sort key, a field name.
Three in one session, 2026-08-21 — a version-keyed plugin cache probed at a flat path
(empty output, **not** `0`, and nearly reported as one); a backtick eaten by
`grep -c "$s"`, returning `0` for a string present exactly once; and `sort` over
`ps lstart`, which orders by **weekday name** and ranked two-day-old processes as the
newest on a machine whose newest was 17 seconds old. **The third returned no zero at
all** — a complete, well-formatted, entirely wrong answer — which is why [[a-truncated-read-is-a-floor-never-a-count-and-a-zero-is]] does
not reach it. Before believing a result, make the instrument find or rank one case
whose answer you already know. (`reconnaissance-patterns:R-104`, widened.)

## Reaffirmed

2026-11-26: The file it is anchored at changed in the move of the probes to boxes; the rule itself is unchanged.

2026-12-21: Checked docs/boxes/runtime/probes/readme.md diff (7df9d387c, 87bd69305 only removed template-duplicate sections and aligned summaries); this measurement law is unchanged.
