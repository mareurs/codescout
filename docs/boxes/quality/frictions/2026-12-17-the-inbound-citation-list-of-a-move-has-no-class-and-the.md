---
kind: entry
status: duplicate
title: The inbound citation list of a move has no class, and the frozen flag does not match its comment
closed: 2026-12-18
created: 2026-12-17
entry_kind: friction
log:
- '2026-12-17 inbox created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-18 inbox -> duplicate codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
severity: low
status_since: 2026-12-18
---

**What happened:** `inbound_path_citations` of `doc(move)` mixes live documents, audit logs (`.codescout/audit/*.jsonl`), recorded eval data (`docs/evals/data/`), archived issues and eval preregistrations. The tool gives no class, so I wrote an exclusion list by hand.

**Evidence:** the `PathHit.frozen` comment in `src/librarian/tracker_migration/inventory.rs` says "the file is frozen (`CLAUDE.md`, a memory); nothing edits it". In the inventories, `frozen` was true for manual pages (`docs/manual/src/concepts/*.md`), archived issues and a research report, and false for live trackers. Nothing marks an eval preregistration as immutable: my helper repointed links in `docs/evals/rule-injection-timing-preregistration.md`, `rule-tell-controls.md` and `rule-tell-detection.md` (commit `1c93f822b`). Whether editing a path link in a preregistration is acceptable is a policy question that no document answers.

**Wanted:** one declared class per citing file (live, archive, recorded data, immutable), read from the file or its folder, and one rule per class.

**Promoted from:** [[2026-11-25-the-inbound-citation-list-of-a-move-has-no-class-and-the]]

## Closed

Defect filed as quality/bugs 2026-12-18-the-inbound-citation-list-of-a-move-has-no-class-so-an; the bug tracks the fix and its re-measure.
