---
kind: collection
title: Claim decay
lifetime: ledger
commit: new-entries
entry_kinds:
- claim
hot_cap: 12
initial_status: open
key_style: dated
stale_after: 30d
statuses:
  open: open
  check-proposed: open
  fixed-once: open
  check-shipped: terminal
template: issues
template_version: 1
---

# Claim decay

A durable written claim that is, or becomes, false, where no process event is scheduled that would repair it. The defect is not the wrong text. It is the missing repair trigger. This ledger is evidence, not narrative: one entry per instance, each pointing at the place that tells the story in full. It exists to be queried, so that a decay kind that recurs on a surface with no instrument watching it becomes an automated check (`librarian(action="doctor")`, `audit_doc_refs`, `link_scan` or a test).

## When to open an entry

The test: is the claim's truth coupled to a substrate that can change after the claim is written, with no event scheduled to re-check it? Whether the claim was true when written is not the test.

- `decayed`: true when written, the substrate moved, nothing re-checks. In scope.
- `anticipated`: false when written, but its truth hangs on an event that could still fire, and nothing re-checks either way. In scope.
- `never-true`: false when written, and no change of the substrate could have made it true. Not here: it is an ordinary error, so fix it and file a bug if it needs one.

Name these states in text. Never number them.

## Statuses

- `open`: the instance exists and nothing repairs it.
- `check-proposed`: a detector is proposed and not built.
- `fixed-once`: the instance was repaired once and nothing guards the repair, so it can decay again.
- `check-shipped`: a detector is built and runs. The class is closed for this instance.

Move an entry with `codescout box claim-decay close <entry> check-shipped --text reason -`.

## How to add

Run `codescout box claim-decay add --title "<the claim, and that nothing repairs it>" --kind claim --text body -` and give the entry template below on stdin. `add` refuses an empty body.

## Entry template

**Site:** `path:line` where the claim is written.

**Asserted:** what it says. **Actual:** what is true, measured today.

**Repair trigger:** which event was supposed to fire, and why it did not.

**Detectable by:** the instrument that would catch it, or why none can.

**Narrated in:** `<ledger>:<ID>`, the entry that tells the full story.
