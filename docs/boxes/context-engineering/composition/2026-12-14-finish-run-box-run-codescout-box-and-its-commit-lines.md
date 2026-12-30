---
kind: entry
status: current
title: 'finish-run-box: run codescout box and its commit lines'
anchors:
- docs/boxes/context-engineering/composition/files/2026-12-14-finish-run-box-run-codescout-box-and-its-commit-lines/finish-run-box.md sha256:42845430afb327336076e950d07835f08a6231dfd6e1ddba02adb5b4e4e93604
created: 2026-12-14
entry_kind: fragment
log:
- '2026-12-14 current created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-14 current confirmed codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-26 current confirmed codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-30 current confirmed codescout:e6292c59-ac37-453e-a513-740893e6257f'
status_since: 2026-12-30
---

**Holds:** Make the box `memories/core`, which also makes the root index and the root ledger, file the two memories in it, and run the commit lines each call prints; the first of them adds the opt-in line to `.gitignore`, and its commit line takes that file.

**Part of:** [[2026-12-13-the-onboarding-agent-reads-onboarding-prompt-in-the-response]]

**Provides:** [[2026-12-14-the-prompt-has-the-agent-commit-only-after-a-yes]]

## Reaffirmed

2026-12-30: fa183785d: the first `box new` makes the root index and the root ledger, so the fragment lost its `codescout box` step and the entry text was updated.

2026-12-30: c352815b1: the opt-in line in the root .gitignore of the checkout counts before its commit; only that wording of the segment changed, and what the entry holds is the same.
