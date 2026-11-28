---
kind: entry
status: done
title: Anchor the seven existing decisions and read the suspect rate two weeks later
closed: 2026-11-27
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-27 open -> done codescout:beaa3221-07bf-4eb9-b2b0-bced02a5f63c'
source: operator follow-up of the box timeline, build step 10, 2026-11-22
status_since: 2026-11-27
---

**Open.** The seven decisions of the repository (horizon 2, context-migration 1, residuals 4) are in force and unanchored: `codescout box decisions` shows no suspect and no fresh one. The timeline gives a decision a fresh or suspect state only after `reaffirm --anchor <target>` hashes the code it rests on (the target must equal HEAD).

What would close it: choose the targets for each decision (a symbol such as `src/cli/boxes/core.rs#CORE`, a heading of a `.md` file, or a file), run `codescout box <box> reaffirm <entry> --anchor <target>` for each, and read the suspect rate with `codescout box decisions` two weeks later (about 2026-12-06 if anchored on 2026-11-22). A rate near zero says the anchors are too coarse or the decisions rest on nothing that changes; a high rate says the anchors are too wide.

## Closed

Checked at the bytes on 2026-11-27: the premise (seven decisions, unanchored) no longer held. The horizon and residuals decisions already carry anchors, and the adr box holds 23 decisions, 21 of them anchored. Eight decisions were unanchored; one now is: the artifact-identity decision is anchored to src/librarian/tools/old_row.rs#ROWS_STOPPED_REMEDY (bcbecef1e), the refusal that replaced the old arm, and its stale "Unanchored" paragraph is rewritten. The other seven stay unanchored, by ruling: "codescout builds no claim-checker" is a decision to build nothing, so no code carries it; [[provenance-subsystem-recovered-entries:PV-15]], [[provenance-subsystem-recovered-entries:PV-17]], [[provenance-subsystem-recovered-entries:PV-18]], [[provenance-subsystem-recovered-entries:PV-24]] and [[2026-11-25-pv-63-the-programme-now-yields-zero-buildable-interventions:PV-63]] are research questions of the provenance programme with no code yet; the context-migration History decision concerns a document of the claude-plugins repository. An anchor on any of them would be a target that never changes, the case this entry warned about. Suspect rate read on 2026-11-27 (codescout box decisions): adr 7 of 23, horizon 2 of 2, residuals 1 of 4, provenance-subsystem 0 of 5, context-migration 0 of 2. Read the adr rate again after 2026-12-06: a rate that stays near a third says the anchors sit on code that changes weekly (annotate_write_path, call_content, find_semantic_anchors); then narrow them to the lines that carry the decision.
