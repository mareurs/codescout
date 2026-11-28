---
kind: entry
status: promoted
title: 'RC-37: Relaunching the labeller paid for model calls again and overwrote the prior labels and header'
closed: 2026-11-25
created: 2026-11-25
entry_kind: catch
log:
- '2026-11-25 promoted created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** RC-37
**Author:** 571eb3d6
**Bug:** [[2026-09-26-codex-labeller-run-overwrite]]
**Cluster:** cluster/declared-not-wired
**Date:** 2026-09-26
**Fix:** 14346eb4 (patch-id c453deb0228aff223e47e6346ee778cdcab66d6f)
**Lesson home:** memory:eval-design
**Outcome:** fixed
**Promotion:** promoted
**Reviewer:** Codex
**Source:** docs/research/2026-09-26-codex-phase1b-labelling-preflight-review.md
**Title:** Relaunching the labeller paid for model calls again and overwrote the prior labels and header
**Promoted to:** .codescout/memories/eval-design.md@6e416ff5 § A one-shot evaluation owes a run contract

### RC-37 — Relaunching the labeller paid for model calls again and overwrote the prior labels and header

**Missed:** `mkdir(exist_ok=True)` plus reused filenames meant "run once" was never enforced.
**Found by:** a fake-model run into a directory that already held results.
**Lesson:** "run once" needs an exclusive reservation of the output location before any model call.
