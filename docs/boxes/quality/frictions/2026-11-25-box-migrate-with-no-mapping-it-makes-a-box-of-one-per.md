---
kind: entry
status: inbox
title: 'box migrate: with no mapping it makes a box of one per collection and says nothing about grouping'
created: 2026-11-25
entry_kind: friction
friction_kind: other
log:
- '2026-11-25 inbox created codescout:e92f6828-30de-424b-8042-683a37e13e68'
session: e92f6828-30de-424b-8042-683a37e13e68
severity: low
status_since: 2026-11-25
tool: codescout box migrate
---

On claude-plugins the dry run printed 'mapping: none (every collection becomes a box of one)' and then 8 boxes of one collection (runtime, runtime-residuals, recon and the rest). The operator wanted runtime holding runtime, residuals and recon, and saw it only after --apply and the commit, when migrate could no longer regroup (see the other entry). A dry run with several collections and no mapping could say that --mapping groups them and show the file format.
