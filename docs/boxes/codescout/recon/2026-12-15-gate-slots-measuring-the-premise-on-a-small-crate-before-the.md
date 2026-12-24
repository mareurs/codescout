---
kind: entry
status: done
title: 'gate-slots: measuring the premise on a small crate before the fix, and the new size on a cold build'
closed: 2026-12-24
created: 2026-12-15
entry_kind: win
log:
- '2026-12-15 open created codescout:0156d842-1900-4c26-aa21-990727c3e47e'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the summary said "cargo keeps the old outputs when the settings change", and that a new slot "shrinks to about 15 GB". Neither was measured. I built a small crate in one target dir with default settings, then with `CARGO_PROFILE_DEV_DEBUG=line-tables-only` and `CARGO_INCREMENTAL=0`: 71 MB. A cold build with the same settings held 55 MB. For the size claim I built the gate's four compile steps cold in a separate target dir: 11.3 GB.

**What I did:** I wrote the fix only after the 71 against 55 result. I corrected the claim from "about 15 GB" to 11.3 GB, with the limits (no test run, no doctests).

**Counterfactual:** without the first measurement, the fix would have rested on one slot growing from 34 to 50 GB, where other sessions also lease slots. Without the second, a figure that was a guess would have gone into the report as a result.

**Worth keeping:** one small experiment can prove a mechanism in a minute. Do it before building a fix on it.

## Closed

A general habit that names nothing of this repository. Measure the premise with a small experiment before the fix.
