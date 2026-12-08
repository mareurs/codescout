---
kind: entry
status: fixed
title: A bug could be filed with no severity from the issues template, and an edit could remove a required field
anchors:
- src/cli/boxes/templates/issues/readme.md sha256:5f4cb5126855393c6ececae91dd77f43cada1af225731e6e51c0e18c8702ada3
closed: 2026-12-08
created: 2026-12-08
entry_kind: bug
log:
- '2026-12-08 open created codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
- '2026-12-08 open -> landed codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
- '2026-12-08 landed -> fixed codescout:7e1e8036-5985-4b9b-8ddd-1812f9cf971c'
severity: medium
status_since: 2026-12-08
---

**Summary:** a bugs box made from the built-in `issues` template accepted a bug with no `severity`. In every box, `edit` could remove a field that the readme declares `required: true`.

**Symptom:** `add --title ...` exited 0 and the entry had no `severity`. `edit <entry> '{"fields":{"severity":null}}'` exited 0 and removed the line.

**Reproduction:** in a new repository, `codescout box new issues demo --title Demo`, then `codescout box demo add --title x`.

**Root cause:** `78b614764` added `required: true` to the readme of quality/bugs only, not to `src/cli/boxes/templates/issues/readme.md`. `apply_fields` in `src/librarian/lifecycle/write.rs` did not read `required_fields`. Measured 2026-12-08 by both runs above.

**Evidence:** on 2026-12-08, 116 of 274 entries of quality/bugs held no `severity`; the newest was created 2026-12-03.

**Fix:** template version 3 requires `severity` and shows how to give it; `apply_fields` refuses the removal of a required field that the entry holds (`WriteProblem::FieldKept`).

**Tests added:** `the_issues_template_requires_severity_and_says_how_to_give_it`, `an_edit_cannot_remove_a_required_field_that_the_entry_holds`.

**Resume:** not changed by this fix: readmes of boxes made from template version 2 (claude-plugins `bugs/bugs` and `codemode/issues`, `overseer/issues`); existing entries with no `severity`; legacy `docs/issues/` files; `trackers apply`, which renders through `render_entry` and does not check required fields (read in code, not run). `add --severity high` was ignored with a note; `4d110077c` makes `add` take `--<field> V`.

## Fix provenance

- **SHA:** `1d359e446707c33781aa3ffd910d6f5cea69e3b4` (`experiments`)
- **patch-id:** `2689f8d72670776d8dcce9dc540be60454123537`

## Closed

Cause removed in 1d359e446. Both regression tests failed before the fix and pass after it; `./scripts/gate.sh` exited 0. Both reproductions are refused by a binary built from the fixed tree.
