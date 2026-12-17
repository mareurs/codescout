---
kind: entry
status: done
title: A tracker whose History is narrative, not entries, keeps the History as a research document and moves only the audits into the box
closed: 2026-12-17
created: 2026-11-25
entry_kind: decision
log:
- '2026-11-25 open created codescout:49e636cc-40a1-4734-b0a8-38417b41be6c'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What we decided (2026-11-25, claude-plugins, `prompt-hamsa-audit-log`):** the flat tracker held two kinds of content. The 24 audits (rows in the catalog, plus six record sections `A-1` to `A-6`) became entries of the box `prompt-hamsa`. The 634-line `## History` section (17 dated narratives of experiments and laws, many with no audit row) moved with `doc(move)` to `docs/research/2026-11-25-prompt-hamsa-audit-history.md` and was cut to that section, byte-identical to the old lines 256 to 889. Four entries whose audit a History section names carry a `**History:** <path> § <heading>` line.

**Why:** a History section is a research log, not a list of predictions. The box statuses (`held`, `partial`, `failed`) mean the outcome of an audit, so a law or an experiment has no honest status there.

**The other way, and why not:** one box entry per History section. It forces a status on text that has none, and 17 entries would bury the 24 audits in the hot view.

**To reverse:** `doc(move)` the file back and split it; nothing was rewritten, so the text is intact. Git keeps the header sections (Scope, Row schema, How to maintain) that were dropped because they described the params mechanics.

## Closed

Swept 2026-12-17. The move is complete: claude-plugins docs/research/2026-11-25-prompt-hamsa-audit-history.md exists and the box prompt-hamsa holds 85 files.
