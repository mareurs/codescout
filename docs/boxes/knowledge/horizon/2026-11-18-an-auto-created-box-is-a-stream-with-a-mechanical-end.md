---
kind: entry
status: adopted
title: An auto-created box is a stream with a mechanical end
closed: 2026-12-28
created: 2026-11-18
entry_kind: direction
log:
- '2026-11-18 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
- '2026-12-28 open -> adopted codescout:943dc9ff-948c-463a-98de-8b5947a7b15b'
source: conversation with the operator, 2026-11-18, session 65d9443f
status_since: 2026-12-28
when: later
---

**Claim:** a mechanism may create a box only when the same mechanism can end it. A box that a mechanism creates is a stream, has an owner, and has an end condition that a program can evaluate. Ending is an archive move, never a delete.

**Rests on:** [[2026-11-18-a-box-can-hold-any-subject-not-only-code]]

**What exists (read 2026-11-18):**

- Creation: `doc(create)` with `kind: collection` writes a collection readme. This ledger was made that way.
- Ending: a stream moves whole into `streams/archive/`. No file name changes, so every key and every citation stays valid (`docs/superpowers/specs/2026-11-11-tracker-lifecycle-design.md`, D3). A real delete would break each citation of the box.
- One mechanical signal: the check `stream_all_terminal`.

**What is missing:**

- `exit_when` is prose that a person judges.
- `doctor` reports and never moves. A verb may commit only the new entries it created, not a change to an existing file (`docs/superpowers/specs/2026-11-17-box-pattern-design.md`, section 6). Maintenance that acts is project 3 of that spec and is not designed.
- A new box gets its verbs by copy, so automatic creation needs a set of reviewed verbs to copy from.

**Why the rule joins creation and ending:** the old tracker system decayed through trackers that nobody ended. 53 of 90 trackers were missing from `docs/TAXONOMY.md`, and 106 closed bugs were not archived (the box spec, section "Evidence"; not measured again). Creation without an end repeats that, and faster.

**Safety:** a verb runs with the user's full rights (`.codescout/harness.md`, section "Safety"). Automatic creation may copy only verbs that were reviewed. It must never write new code.

**What would show it is wrong:** a useful end condition that cannot be stated as a check on the entries of the box.

## Closed

The rule is recorded and in use: a mechanism may create a box only when the same mechanism can end it.

**Promoted to:** [[2026-11-21-box-lifetimes-templates-promotion-design]]

[[2026-11-22-default-box-design]] and [[2026-11-24-box-template-bundles-design]] rest on it too. The steps of the lifetimes spec with no plan stay in [[2026-11-21-build-steps-1-3-4-and-5-of-the-box-lifetimes-spec-have-no]].
