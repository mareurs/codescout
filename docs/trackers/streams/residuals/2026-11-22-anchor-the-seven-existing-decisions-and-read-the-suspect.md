---
kind: entry
status: open
title: Anchor the seven existing decisions and read the suspect rate two weeks later
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
source: operator follow-up of the box timeline, build step 10, 2026-11-22
status_since: 2026-11-22
---

**Open.** The seven decisions of the repository (horizon 2, context-migration 1, residuals 4) are in force and unanchored: `codescout box decisions` shows no suspect and no fresh one. The timeline gives a decision a fresh or suspect state only after `reaffirm --anchor <target>` hashes the code it rests on (the target must equal HEAD).

What would close it: choose the targets for each decision (a symbol such as `src/cli/boxes/core.rs#CORE`, a heading of a `.md` file, or a file), run `codescout box <box> reaffirm <entry> --anchor <target>` for each, and read the suspect rate with `codescout box decisions` two weeks later (about 2026-12-06 if anchored on 2026-11-22). A rate near zero says the anchors are too coarse or the decisions rest on nothing that changes; a high rate says the anchors are too wide.
