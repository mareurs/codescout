---
kind: entry
status: landed
title: Skill-owned boxes (recon, hygiene, pika, frictions) are created as separate top-level boxes in each project instead of collections of one  box
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:46818b49-32a9-4f9e-bb0f-b1836ac08020'
- '2026-12-04 open -> landed codescout:5f8d3884-e23f-4ddc-961d-95e530f2e259'
severity: med
status_since: 2026-12-04
---

**Observed (MRV-poc, 2026-12-01):** `codescout box` lists 17 top-level boxes. Several exist only because a codescout skill or tool owns them: `recon` (skill `codescout-companion:reconnaissance`, template `recon-box`), `hygiene` (skill `tracker-hygiene`, template `hygiene-box`), `codescout/frictions` and `frictions/frictions` (friction with codescout tools). They sit beside the project's own boxes (`adr`, `bugs`, `retrieval-lanes`, `uat-feedback`), and `recon` alone holds 96 of about 274 live entries. The same layout is visible in this repository: `docs/boxes/hygiene` is top-level and `recon` sits under `runtime/`.

**Why it is a defect:**
- A reader cannot tell project knowledge (decisions, research, bugs) from tool meta-work (recon, hygiene, friction) in the box list.
- The addresses repeat the name (`recon/recon`, `codescout/hygiene`, `frictions/frictions`), so the box level carries no information.
- The two friction boxes overlap: `frictions/frictions` holds entries about `trackers apply`, a codescout tool, which is the scope that `codescout/frictions` declares.
- The session-start hot view shows only 8 boxes and cuts at 6000 bytes. The meta boxes use that budget before the project boxes.
- `codescout box check` reports "no findings" on all of this. It checks keys and scripts, not layout.

**Expected:** One box named `codescout` for everything that only codescout work produces. Its collections are `recon`, `hygiene`, `frictions`, and the pika and probe logs. Skill templates (`recon-box`, `hygiene-box`, `pika-box`) create their collection inside it by default. The other boxes stay project boxes (adr, bugs, research, decisions) so an agent that works on a task finds them first.

**Landed (claude-plugins:5c91d9e8):** the recon, hygiene and pika skills (and their migration notes) now run `box new <template> codescout/<name>`; checked in a scratch repo: all three nest under `codescout`, and the bare `codescout box recon` still resolves. The SessionStart hygiene nudge hard-coded `docs/boxes/codescout/hygiene`; it now reads `codescout/hygiene` and the older path (two new tests). Existing boxes are not moved. Not done: the two friction boxes (a tool, not a skill) and `prompt-hamsa` (same defect, its skill still runs `box new <dir>/box prompt-hamsa`); `tests/lib/tracker-migration-fixture.sh:121` still makes the old layout; the plugin version is not bumped.

**Open points (not verified):**
- Whether `box migrate` can move an existing top-level collection into another box with its state and [[keys]] rewritten. Its help describes a mapping file (`{"boxes": {"<box>": [...]}}`) for the first migration only.
- Whether `box check` can warn when a skill-owned collection is not under `codescout`.
