---
kind: entry
status: open
title: 'Leftover of a reproduction: the resident scratch box of the throwaway repository repro1 under ~/.cache/codescout-resident/repro1'
created: 2026-12-18
direction: box
entry_kind: residual
log:
- '2026-12-18 open created codescout:53442150-b8fe-42da-8e11-5db8672645c2'
source: session 2026-12-18, bug residuals-cannot-hold-an-open-question
status_since: 2026-12-18
---

**Left:** to reproduce the promote refusal of a scratch `question`, a session made a throwaway git repository `repro1` in its scratchpad and ran `codescout box scratch add` and `promote` there. That made `~/.cache/codescout-resident/repro1/` (a scratch box with one entry, status promoted). No sweep of a real checkout removes it, because the box records the repro1 checkout.

**From:** the measurement of quality/bugs `2026-12-18-residuals-cannot-hold-an-open-question-and-revisit-by-takes`.

**Next:** check that no other session uses the name `repro1`, then remove `~/.cache/codescout-resident/repro1/` (and the scratchpad repository, if it still exists).
