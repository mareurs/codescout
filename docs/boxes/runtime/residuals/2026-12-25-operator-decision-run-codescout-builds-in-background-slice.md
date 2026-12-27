---
kind: entry
status: dropped
title: 'Operator decision: run codescout builds in background.slice on the laptop, or not'
closed: 2026-12-27
created: 2026-12-25
entry_kind: residual
log:
- '2026-12-25 open created codescout:d7bb952c-854e-4a61-8f9d-89bcca1a06b1'
- '2026-12-27 open -> dropped codescout:fa612236-1abb-479c-8c03-015abbe31113'
status_since: 2026-12-27
---

**Waits for:** the operator. **When:** after the worktree `light-gate` of the sibling project (one whole Node test suite at a time) and the codescout worktree `gate-branch-refusal` (no full gate on a branch) are merged, and only if the laptop is still slow during builds. Both merged on 2026-12-26 (5ffb534e there, baf5e6b62 here), so only the second condition is open: use the laptop for a few days of parallel work first.

**Question:** may `scripts/gate.sh` and `scripts/with-slot.sh` start their builds with `systemd-run --user --scope --slice=background.slice`? Measured 2026-12-26 on one CPU for 4 s: a normal app got 3.04 s and 3.12 s against 0.88 s and 0.84 s for the build; with `nice 10` it was an even split, so `nice` is no alternative.

**Cost:** the build leaves the cgroup of its session, so stopping the session no longer ends it; the wrap must come before the slot lease, because systemd-run dropped an inherited fd.

**Recommendation:** not now. Details: [[runtime/residuals/2026-12-25-gate-contention-on-the-laptop-approach-a-one-warm]]

**Promoted from:** scratch box of session d7bb952c-854e-4a61-8f9d-89bcca1a06b1, entry 2026-12-25-operator-decision-run-codescout-builds-in-background-slice

## Closed

Decided 2026-12-27 for the operator: not now. Open it again when the laptop stays slow during builds.
