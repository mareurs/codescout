---
kind: entry
status: dropped
title: 'codescout''s own prompt-hamsa-audit-log: 50 params rows, 53 audit headings, outcome is free text, so each status is a judgment'
closed: 2026-12-17
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-17 open -> dropped codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What happened (measured 2026-11-25, codescout, read-only against `~/.local/share/librarian/catalog.db`):** the ledger `docs/trackers/prompt-hamsa-audit-log.md` has 50 rows in the `audits` params (175 KB), 53 audit headings in the file ([[2026-11-25-a-48-session-opener-how-to-decide-block-measure-before:A-48]], [[2026-11-25-a-54-system-prompt-md-two-main-session-only-bullets-removed:A-54]] and [[2026-11-25-a-56-onboarding-prompt-and-iron-law-3-guide-cut-candidates:A-56]] have a heading and no row) and ids up to [[2026-11-25-a-56-onboarding-prompt-and-iron-law-3-guide-cut-candidates:A-56]]. The sidecar `docs/augmentations/docs-trackers-prompt-hamsa-audit-log.yaml` holds no params. `trackers inventory` sees 53 records, tokens repeated in nested headings ([[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]], [[2026-11-25-a-29-relocate-the-routing-clause-state-it-once-when-the:A-29]] and 23 more) and index rows A-41..A-43 with no record heading.

**Facts read:** the `outcome` field is free text (8 rows empty, the others begin with `**RUN 2026-08-28, n=35/arm`, `**held + shipped**`, `**refuted`, `**NOT SUPPORTED` and similar). The box template of the buddy plugin has five statuses (`open`, `held`, `partial`, `failed`, `unobserved`), so each of the 42 scored rows needs a reading of its outcome text.

**Effect:** a script cannot set the terminal status alone. The plan has the script print a table (id, first 80 characters of the outcome, proposed status) and the operator approves it before the entries are written.

**Worth keeping:** when a params field becomes a status, count the distinct values before the plan promises a mapping.

## Closed

Swept 2026-12-17. The log moved to the box codescout/prompt-hamsa (b69998317); the params store it names no longer exists.
