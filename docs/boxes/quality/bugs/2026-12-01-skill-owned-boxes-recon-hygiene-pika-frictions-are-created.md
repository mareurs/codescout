---
kind: entry
status: fixed
title: Skill-owned boxes (recon, hygiene, pika, frictions) are created as separate top-level boxes in each project instead of collections of one  box
closed: 2026-12-11
created: 2026-12-01
entry_kind: bug
log:
- '2026-12-01 open created codescout:46818b49-32a9-4f9e-bb0f-b1836ac08020'
- '2026-12-04 open -> landed codescout:5f8d3884-e23f-4ddc-961d-95e530f2e259'
- '2026-12-11 landed -> fixed codescout:97821387-518c-4fff-b9c7-a07bac4fa3ef'
severity: med
status_since: 2026-12-11
---

**Observed (report-poc, 2026-12-01):** `codescout box` lists 17 top-level boxes. Several exist only because a codescout skill or tool owns them: `recon` (skill `codescout-companion:reconnaissance`, template `recon-box`), `hygiene` (skill `tracker-hygiene`, template `hygiene-box`), `codescout/frictions` and `frictions/frictions` (friction with codescout tools). They sit beside the project's own boxes (`adr`, `bugs`, `retrieval-lanes`, `uat-feedback`), and `recon` alone holds 96 of about 274 live entries. The same layout is visible in this repository: `docs/boxes/hygiene` is top-level and `recon` sits under `runtime/`.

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

**Landed in this repository (2026-12-09):** `codescout box mv` (not `box migrate`) moved `hygiene/hygiene`, `pika/pika`, `runtime/recon` and `quality/prompt-hamsa` into the box `codescout`, one commit each. It also split the box `knowledge`, which had 16 live collections (the spec `2026-11-24-box-collections-design.md` revisits at about ten): the 11 `*-session-log` collections went to the box `knowledge-log` (10 live, 1 ended). `knowledge` keeps 6 ledgers. The first open point is answered: `box mv` moves a collection between boxes with its state and its `[[keys]]`. Still open: the two friction boxes (`quality/copilot`, `quality/frictions`) stay where they are; `box check` does not warn about a skill-owned collection outside `codescout`; `box mv` prints a commit line that does not stage the deletions of the old folder, and `git add -A -- <folder>` stages them as owner `-`, which the foreign-index guard refuses (stage each deleted path by name). Left as written because they are synthetic fixtures: `src/cli/boxes/mv.rs`, `tests/cli_box.rs`, `src/librarian/lifecycle/{collection,relayout}/tests.rs`, `src/prompts/mod.rs`, `src/librarian/lifecycle/checks.rs`. Open: 9 findings of `audit-doc-refs` in the moved entries are not in the baseline (mostly `scratchpad/...` refs); it is not verified that they are new.

**Landed in claude-plugins (2026-12-09, `claude-plugins:d20dc762`, not pushed):** the `prompt-hamsa` skill and its `migration.md` run `box new <skill dir>/box codescout/prompt-hamsa`; `tests/lib/tracker-migration-fixture.sh` makes `codescout/hygiene`; `tracker-hygiene/SKILL.md` and the companion README name `docs/boxes/codescout/hygiene/`. Checked: `migrating-trackers.test.sh` 217 passed, `tests/test-skill-call-legality.sh` 72 passed; `tests/run-all.sh` has one red suite, `codescout-companion/hooks/io.test.mjs` (`modIo` has `rename`), which this change does not touch. Not done: the plugin version bump (`release.sh` only, and it pushes), and the template tests (`BOX = "pika/pika"`, `"hygiene/hygiene"`, `"recon/recon"`), which pass as written. The nine `audit-doc-refs` findings of the moved entries are in `scripts/audit-doc-refs-baseline.txt` (`9c12a7104`).

## Closed

Verified 2026-12-11. A fresh repository that runs `codescout box new <skill dir>/<template> --title T` for the four skill templates (hygiene-box, recon-box, pika-box, prompt-hamsa/box, from claude-plugins main 7981291e) gets one top-level box, `codescout`, with the collections hygiene, recon, pika and prompt-hamsa. The templates carry `box: codescout` and `collection:`; an explicit address still overrides them. `codescout box check` now prints a layout note for a skill collection outside `codescout` (seen on external consumer: "recon/recon is a skill's collection; move it"). The repositories codescout, claude-plugins, report-poc and external consumer hold their skill collections under `codescout`.

Not part of this fix, kept as written above: (1) the friction boxes `quality/frictions` and `quality/copilot` stay in `quality`, because the default layout of five boxes puts frictions there; (2) `box mv` prints a commit line that does not stage the deletions of the old folder (see the friction entry of 2026-12-09); (3) the plugin version is not bumped, because only `release.sh` bumps it, and it pushes.
