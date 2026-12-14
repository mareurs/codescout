---
kind: entry
status: dropped
title: 'Friction Measurement: READ THIS FIRST — frequency is not friction, and the project has said so three times'
closed: 2026-12-14
created: 2026-12-14
entry_kind: reference
log:
- '2026-12-14 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-14 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-14
---

**Before ranking `err_family` by count and reporting the top family as a friction problem,
read `2026-08-15-tool-usage-investigation:TU-7`.** It exists to stop exactly that:

> *"Ranking error families by count puts `il3_pipe_to_trimmer` (262) near the top. It is
> **healthy**... So frequency is not the signal — recovery is."* — TU-7, 2026-08-15, whose
> augmentation prompt adds that it was *"recorded specifically so it is not re-litigated by
> someone ranking error families by count."*

Sequence, because it is the cautionary tale: TU-7 records it (2026-08-15) → the Iron-Law
Gate Firing Audit replicates it, 96%/3%, and repeats the warning (2026-08-16) →
`tool-usage-patterns:T-25` ranks by count anyway and calls IL-3 "the single largest friction
family in the corpus" (2026-08-19) → a five-agent pass re-derives TU-7 from scratch at ~150k
tokens (2026-08-20). **A well-written negative result with an explicit do-not-re-litigate
note did not survive four days.** The decay was a stale *warning*, not a stale fact, which no
freshness check flags. Live datapoint for `capability-proposals:CAP-7`.

**Part of:** [[friction-measurement-instruments-measured-rates-and-what-not]]

## Closed

Archived 2026-12-14 at the operator's word. The principle (frequency is not the signal, recovery is) and the story of how it was re-derived at about 150k tokens are in the entry 2026-11-25-t-25-il-3-refusals-are-42-of-all-tool-errors-and-the-error of codescout/tool-usage-patterns, which quotes TU-7; the probe entry in quality/probes runs --calibrate against TU-7.
