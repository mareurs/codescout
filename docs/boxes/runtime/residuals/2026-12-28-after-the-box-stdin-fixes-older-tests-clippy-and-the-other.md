---
kind: entry
status: done
title: 'After the box stdin fixes: older tests, clippy and the other write verbs are unchecked'
closed: 2026-12-30
created: 2026-12-28
entry_kind: residual
log:
- '2026-12-28 open created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
- '2026-12-30 open -> done codescout:cb639ab8-c5d6-4286-b936-ff79c6861737'
status_since: 2026-12-30
---

Merged on 2026-12-28 without the gate, by order of the operator: `fa45711ef` (`box edit`, the `run_command` cwd hint) and `68421008c` (`box now`, `box close`, `box scratch edit` and `close`). Only the tests of each change ran.

- [ ] The older tests of `now`, `close` and the scratch verbs, and clippy on `ab662d337` and `9f35db982`, at the next wide run. A failure there may be a test that pins the old behaviour.
- [ ] Run `add`, `promote`, `supersede`, `reaffirm`, `end`, `scratch add` and `scratch promote` with text on stdin beside flags: does one drop it in silence, as quality/bugs 2026-12-28-box-now-box-close-and-box-scratch-edit-close-drop-the-text did?
- [x] Done on 2026-12-29 with the installed build `68421008c`. After the next install: replay the two frictions with status `fixing`, 2026-12-27-box-edit-refuses-a-title-status-or-field-next-to-a-body and 2026-12-28-run-command-the-refusal-of-a-cwd-in-another-repository-does, and close them.

## Closed

All three points are settled. (1) `ab662d337` and `9f35db982` are ancestors of `3ed7cd087`, whose gate is recorded green in [[2026-12-30-the-cap-on-rust-analyzer-servers-what-is-not-covered]]. (2) Run on 2026-12-30 with build `7508faf3e`: `add`, `promote`, `supersede`, `reaffirm` and `scratch add` drop a text on stdin in silence, filed as [[2026-12-30-box-add-promote-supersede-reaffirm-and-scratch-add-drop-the]]; `end` and `scratch promote` take no text. (3) Was done on 2026-12-29.
