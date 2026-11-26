---
kind: entry
status: fixed
title: A same-process switch to a foreign project re-sends the whole 1.7 KB bootstrap guide the model already holds
closed: 2026-11-26
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
- '2026-11-26 open -> fixed codescout:9e5f6732-9d0f-44f4-b520-802d438dc2c4'
related:
- '2026-11-26-guide-resend-my-plan-stored-the-last-root-the-guide-text-is'
severity: low
status_since: 2026-11-26
---

**What happens:** `workspace(activate)` to another project, with a companion rendezvous active, re-arms `project-activation-bootstrap` (`src/tools/config/mod.rs`, `re_arm(PROJECT_SCOPED, ProjectSwitch)`), so the next call ships the whole guide (1,662 bytes). Observed live 2026-11-26 with `activate /home/marius/work/mirela` from the home root, after a restart that had already shipped the 407-byte reminder.

**Why it is waste:** the guide text is static and project-agnostic (recon friction `2026-11-26-guide-resend-my-plan-stored-the-last-root-the-guide-text-is`), and the model still holds it. Measured over 48 h in `.codescout/usage.db` (engine `session-opener`, field `rearm`): 53 of 59 re-sends were `project_switch`; 26 were same-process `workspace(activate)`, 14 of them back to the home root and 12 to a foreign root. The 14 home returns and the restarts are fixed by commits 6e9cb0790 and 37b2be5d4. The 12 foreign switches remain.

**Open design question (not decided):** a foreign project may need the project-scoped topic, so the fix may be to ship the 407-byte reminder on a foreign switch too, instead of the whole guide, or nothing. Compaction and `/clear` must still ship the whole guide.

**Repro:** activate a foreign root, make any codescout call, read the response for `get_guide('project-activation-bootstrap') — first call this session`.

## Closed

Fixed in 4fa2382ef: a genuine switch sets the reminder flag when the model held the opener, so the next call ships the 407-byte reminder, not the 1,662-byte guide. The return to the home root is 6e9cb0790; restarts are 16e55fb8f and 37b2be5d4. Cite the fix by SHA and patch-id (experiments is rebased): patch-id to be added when the branch is pushed.
