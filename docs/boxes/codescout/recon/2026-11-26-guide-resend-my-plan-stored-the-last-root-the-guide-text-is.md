---
kind: entry
status: done
title: 'guide-resend: my plan stored the last root; the guide text is static, so the root is not the question'
closed: 2026-12-24
created: 2026-11-26
entry_kind: friction
log:
- '2026-11-26 open created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** I proposed persisting the last project root so a restart could skip the re-send of the bootstrap guide. The scout of the code shows the guide body is static: `src/prompts/guides/project-activation-bootstrap.md`, 1,431 bytes, one project-bound phrase ("this project's boxes"). The ledger file `<dir>/<session-id>.json` stores only `emitted` (topic to timestamp) and is deleted when empty. A restart keeps the model's context, so the model still holds the text whatever the root is.

**What I did:** Dropped the "persist the root" option. The real question is how to tell "context kept" (restart) from "context lost" (compaction, `/clear`). Compaction already has its own re-arm (`post_compact`).

**Worth keeping:** Measured 48 h: 27 restart re-sends and 14 returns home, about 68 KB. A shorter reminder body for a restart re-arm needs no new on-disk shape.

## Closed

The work it describes has ended. The shorter re-arm body exists.

Evidence: src/prompts/guides/project-activation-bootstrap-reminder.md
