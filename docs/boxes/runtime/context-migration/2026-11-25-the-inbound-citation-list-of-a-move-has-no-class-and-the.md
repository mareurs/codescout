---
kind: entry
status: promoted
title: The inbound citation list of a move has no class, and the frozen flag does not match its comment
closed: 2026-12-17
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:166477e8-bb8f-48f9-9305-fb2060dc9977'
- '2026-12-17 open -> promoted codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What happened:** `inbound_path_citations` of `doc(move)` mixes live documents, audit logs (`.codescout/audit/*.jsonl`), recorded eval data (`docs/evals/data/`), archived issues and eval preregistrations. The tool gives no class, so I wrote an exclusion list by hand.

**Evidence:** the `PathHit.frozen` comment in `src/librarian/tracker_migration/inventory.rs` says "the file is frozen (`CLAUDE.md`, a memory); nothing edits it". In the inventories, `frozen` was true for manual pages (`docs/manual/src/concepts/*.md`), archived issues and a research report, and false for live trackers. Nothing marks an eval preregistration as immutable: my helper repointed links in `docs/evals/rule-injection-timing-preregistration.md`, `rule-tell-controls.md` and `rule-tell-detection.md` (commit `1c93f822b`). Whether editing a path link in a preregistration is acceptable is a policy question that no document answers.

**Wanted:** one declared class per citing file (live, archive, recorded data, immutable), read from the file or its folder, and one rule per class.

## Closed

**Promoted to:** [[2026-12-17-the-inbound-citation-list-of-a-move-has-no-class-and-the]]
