---
kind: entry
status: promoted
title: A plugin skill can ship a box template as a folder, and `box new <folder> <key>` makes the box from it
closed: 2026-12-17
created: 2026-11-25
entry_kind: win
log:
- '2026-11-25 open created codescout:49e636cc-40a1-4734-b0a8-38417b41be6c'
- '2026-12-17 open -> promoted codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What happened (measured 2026-11-25):** no built-in template fitted an audit ledger (`issues` is for bugs, `worklog` has friction/win/residual, `runtime` is a singleton). I put a template folder, `buddy/skills/prompt-hamsa/box/readme.md`, beside the skill, and ran `codescout box new <absolute folder> prompt-hamsa --title "Prompt audits"`. It made `docs/boxes/codescout/prompt-hamsa/readme.md` with `template: box` and `template_version: 1`, and `codescout box prompt-hamsa check` found nothing.

**Without it:** the skill could only tell an agent in another repository to "create the box", with no schema, so each repository would invent its own kinds and statuses, and a score (`held`, `partial`, `failed`) would be a free-text word that no hot view or check could read.

**Worth keeping:** the outcome of an audit is the terminal status of the entry, so an `open` entry is an unscored prediction and `stale_after` flags it. The template name in the readme is the folder name (`box`), so name the folder for the template. Proof that no record was lost: a script that does not share code with the one that built the entries compared every row field and every record section byte for byte with the entry file (24 of 24).

## Closed

Swept 2026-12-17. Carried into claude-plugins buddy/skills/prompt-hamsa/box/readme.md and references/migration.md:10 (box new <skill dir>/box); box new <path> is documented in its help.

**Promoted to:** `buddy/skills/prompt-hamsa/box/readme.md` in the claude-plugins repository
