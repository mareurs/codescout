---
kind: entry
status: fixed
title: The ADR guidance test still requires a second copy of template instructions in the box readme
anchors:
- tests/test_box_adr_template.py sha256:9aed89b926a4e2b9b118811b407ed075b254afe88f8ab9ebc77a0e70e3d69649
closed: 2026-11-28
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:anonymous'
- '2026-11-28 open -> landed codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
- '2026-11-28 landed -> fixed codescout:8be1f019-5144-4ade-800f-60c84abd9d46'
status_since: 2026-11-28
---

## Summary

The Python light lane expects proposal and amendment instructions in both the ADR template and the raw ADR box readme, after the readme switched to inheriting those sections.

## Symptom

`test_body_teaches_how_to_file_a_proposal_and_how_to_amend` fails the first instruction assertion for `docs/boxes/knowledge/adr/readme.md`.

## Reproduction

The Python light lane on 3110f4ee3a7e3bbb426b5aa7deaa99b8ae570566, based on 8bbf74fad4955ae881e4f36016bcdd885345836b, reported 1 failure and 2,847 passing tests. The README, template and test were unchanged by the candidate.

## Root cause

7df9d387c removed the repeated sections from the raw readme. The readme declares `template: adr`, and the CLI inherits the template sections when rendering it.

## Evidence

`codescout box knowledge/adr --full` renders both the proposal command and the amendment procedure. The old test reads the raw source files.

## Fix

Verify that the readme selects the ADR template, then assert the existing guidance in that template.

## Tests added

Update the existing Python test. Run its module and the full gate.

## Fix provenance

- **SHA:** `f603413f2346aa3722c7dc81a8e2db703aedeac6` (`experiments`)
- **patch-id:** `0dbcf5cfeb484d537162c7316f6dc52c9f89216b`

## Closed

Fixed in f603413f2: tests/test_box_adr_template.py asserts the filing and amending text in the template and template: adr in the box readme, which inherits those sections. The Python light lane passes: 2848 passed.
