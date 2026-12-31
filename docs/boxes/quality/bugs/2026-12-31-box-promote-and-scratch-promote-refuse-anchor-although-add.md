---
kind: entry
status: fixed
title: box promote and scratch promote refuse --anchor, although add on the target collection accepts it
anchors:
- src/cli/boxes/scratch.rs sha256:6113cda076e4c25a9efdebeb2fb5c35a8c086ad5dad8c26dfc3b1b57dbe71483
- src/cli/boxes/promote.rs sha256:5a6678b2dccf8f2ab63782048c34aa2f5499ade690a52de3bb7de01547620922
claimed_by: promote-anchor-forwarding
closed: 2026-12-31
created: 2026-12-31
entry_kind: bug
log:
- '2026-12-31 open created codescout:711c98b2-0f50-43a5-ae33-760b668bb0a0'
- '2026-12-31 open -> taken codescout:711c98b2-0f50-43a5-ae33-760b668bb0a0'
- '2026-12-31 edited:claimed_by codescout:711c98b2-0f50-43a5-ae33-760b668bb0a0'
- '2026-12-31 taken -> landed codescout:f3937d7f-09f6-4533-9e67-dbfd510252e2'
- '2026-12-31 landed -> fixed codescout:f3937d7f-09f6-4533-9e67-dbfd510252e2'
severity: low
status_since: 2026-12-31
---

**Symptom:** `codescout box scratch promote <entry> --to quality/bugs --kind bug --severity med --anchor <file>` (and core `codescout box <src> promote <entry> --to <dst> --anchor <file>`) refuses with:
`NOT DONE: '--anchor' is not a flag of 'promote' or a field declared by the target collection`.
Yet `add` on the same target collection accepts `--anchor <file>`, and target collections such as `quality/bugs` declare `write: anchors on bug` and ask for anchors at filing time.

**Root cause:** Both `ScratchPromote::fields_of` (`src/cli/boxes/scratch.rs:1866-1910`) and core `target_fields` (`src/cli/boxes/promote.rs:765-805`) pass unknown `--<flag>` tokens only through `declared_fields` / `consume_field_flag` against `schema.fields`, without extracting `--anchor <path>` (repeatable) and forwarding the anchors to the target `write::add` call.

**Observed cost:** Handed off from helper `a68-stratified-t1-verdict` (`891cf4ff-63ff-4a84-a63b-ab3c2fe013f2`): three refused `promote` calls, followed by three manual `add` calls plus three `scratch close` calls instead of three `promote` calls.

**Expected:** Accept repeatable `--anchor <path>` on `box promote` and `box scratch promote` and forward those anchors (merged with any existing source anchors) to the destination `add`.

## Fix provenance

- **SHA:** `eaca0c605c779e65d90459c79733bcc5a7d82f93` (`promote-anchor-forwarding`)
- **patch-id:** `c4b33310da2a4beb0b6b9394bd2238e095d670b3`
- **SHA:** `41d8d1832090c5fe25900e2b048bf8ba7a2cecbf` (`promote-anchor-forwarding`)
- **patch-id:** `5cac42e3fef010d58393a7dcbf87c63bb9f961b1`
- **SHA:** `939bcc613e873c9360af0c0b95e6cfb6b7d43645` (`promote-anchor-forwarding`)
- **patch-id:** `7585f36c550552323236e808966ccbe07c922230`
- **SHA:** `2bd7ac78a37e56c006890ea5bb092e2ff7881148` (`promote-anchor-forwarding`)
- **patch-id:** `fcc3446d4e0364dd1cf0762f2d620631043c9e8d`

## Closed

`box <src> promote` and `box scratch promote` take a repeatable `--anchor TARGET` (also `--anchor=TARGET`) and `--distinct-from KEY`, and forward them to the `add` of the destination. The anchors of the source go first, a repeated one is written once, and `--to-file` refuses both flags.

An anchor that only the source brings never stops a promotion. It is left behind, with a note that says why, when the target kind takes no anchors, when its file is gone or moves with the entry, or when a live entry holds it. An anchor of the call is refused as `add` refuses it.
