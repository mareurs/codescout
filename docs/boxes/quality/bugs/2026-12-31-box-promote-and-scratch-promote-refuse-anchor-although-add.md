---
kind: entry
status: taken
title: box promote and scratch promote refuse --anchor, although add on the target collection accepts it
anchors:
- src/cli/boxes/scratch.rs sha256:6113cda076e4c25a9efdebeb2fb5c35a8c086ad5dad8c26dfc3b1b57dbe71483
- src/cli/boxes/promote.rs sha256:5a6678b2dccf8f2ab63782048c34aa2f5499ade690a52de3bb7de01547620922
claimed_by: promote-anchor-forwarding
created: 2026-12-31
entry_kind: bug
log:
- '2026-12-31 open created codescout:711c98b2-0f50-43a5-ae33-760b668bb0a0'
- '2026-12-31 open -> taken codescout:711c98b2-0f50-43a5-ae33-760b668bb0a0'
- '2026-12-31 edited:claimed_by codescout:711c98b2-0f50-43a5-ae33-760b668bb0a0'
severity: low
status_since: 2026-12-31
---

**Symptom:** `codescout box scratch promote <entry> --to quality/bugs --kind bug --severity med --anchor <file>` (and core `codescout box <src> promote <entry> --to <dst> --anchor <file>`) refuses with:
`NOT DONE: '--anchor' is not a flag of 'promote' or a field declared by the target collection`.
Yet `add` on the same target collection accepts `--anchor <file>`, and target collections such as `quality/bugs` declare `write: anchors on bug` and ask for anchors at filing time.

**Root cause:** Both `ScratchPromote::fields_of` (`src/cli/boxes/scratch.rs:1866-1910`) and core `target_fields` (`src/cli/boxes/promote.rs:765-805`) pass unknown `--<flag>` tokens only through `declared_fields` / `consume_field_flag` against `schema.fields`, without extracting `--anchor <path>` (repeatable) and forwarding the anchors to the target `write::add` call.

**Observed cost:** Handed off from helper `a68-stratified-t1-verdict` (`891cf4ff-63ff-4a84-a63b-ab3c2fe013f2`): three refused `promote` calls, followed by three manual `add` calls plus three `scratch close` calls instead of three `promote` calls.

**Expected:** Accept repeatable `--anchor <path>` on `box promote` and `box scratch promote` and forward those anchors (merged with any existing source anchors) to the destination `add`.
