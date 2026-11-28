---
kind: entry
status: done
title: 'SRI-16: Overflow hint on a heading-scoped `artifact(get)` points at metadata'
closed: 2026-11-25
created: 2026-11-25
entry_kind: task
log:
- '2026-11-25 done created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** SRI-16
**Notes:** DONE 2026-09-01, bb4688fd (patch-id 5e6ff450ad5eaf822283499492288b7ded15faf3, experiments). Root cause sharper than the bug file guessed: default_json_path_hint is ARRAY-SELECTING by design (largest array within a bounded depth), and a scoped get answers with a `body` STRING - so it structurally cannot return $.body whatever the caller passed, and preview.headings wins by being the largest array. That heuristic was itself the fix for an earlier form of the same class (archive/2026-08-15-jsonpath-subset-defeats-the-overflow-recovery-hint), so this is the class surviving in the one shape its remedy cannot express. Fixed by overriding json_path_hint on LibrarianAdapter (NOT on the librarian's own Tool trait - two traits, and the librarian's has no such method), delegating to a free scoped_body_hint so it is testable without building an adapter. Keyed on body_meta not body alone: body appears on a FULL read too, where the array rule is still better. 2 tests, 2 mutations: always-None kills both (second reports the exact defect); key-on-body-alone kills exactly the full-read row, which is why that row is annotated do-not-delete. NOT done and not owed: the preview.headings suppression measurement.
**Status:** done
**Task:** A heading-scoped artifact(get) that overflows hints at $.preview.headings[*] instead of $.body

## SRI-16 — Overflow hint on a heading-scoped `artifact(get)` points at metadata

**Status:** done 2026-09-01 — `bb4688fd` (patch-id `5e6ff450ad5eaf82`), small as scoped. Patch-id
re-verified 2026-09-11 against the live tree.
**Valid:** dated 2026-09-01
**Bug:** `docs/issues/archive/2026-09-01-heading-scoped-get-overflow-hint-points-at-metadata.md`

**Why:** when a heading-scoped `get` overflows, the envelope's `hint` names
`json_path="$.preview.headings[*]"` — the heading map — though the caller passed `heading=`
and wants `$.body`. Following the hint costs a wasted call. `src/librarian/adapter.rs:471`
states the right principle already ("the answer the action was asked for"); the mapping is
fixed rather than argument-aware, which is [[2026-11-26-bl-19-overflow-envelopes-with-no-compact-summary-waste-a:BL-19]]'s own failure mode in a narrower form.

**Shape:** branch the hint on the arguments — `heading` / `headings` / `start_line` present
→ lead with `$.body`, and where the body will itself overflow, name the line-slice form
directly so the caller skips a hop.

**Measure before extending it:** the envelope carries `preview.headings` even for a
heading-scoped read (20 heading objects for `issue-clusters.md`), competing with the body
for the ~9 KB inline budget. If sections routinely sit just over the budget because of that
metadata, suppressing it **removes calls** rather than re-pointing them — which changes the
value of this task. Not yet measured.

**Acceptance:** a table test over `(args, expected_hint_json_path)` whose `heading` row
fails against today's tree.
