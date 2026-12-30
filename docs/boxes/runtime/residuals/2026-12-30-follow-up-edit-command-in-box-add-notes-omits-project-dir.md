---
kind: entry
status: done
title: Follow-up edit command in box add notes omits --project <dir> when the add used --project
closed: 2026-12-30
created: 2026-12-30
direction: box
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:39a178c4-a5d7-4638-9de0-0b2fffe5687f'
- '2026-12-30 edited:claimed_by codescout:39a178c4-a5d7-4638-9de0-0b2fffe5687f'
source: box-add-template-note-and-commit-subdir
status_since: 2026-12-30
---

Identified during `box-add-template-note-and-commit-subdir` (`12c9edc87`): the follow-up `codescout box <box> edit <entry> ...` command printed in `box add` notes omits `--project <dir>` when the `add` call itself passed `--project <dir>`.

**Next step:** Thread the `--project` flag into the note builders via `src/cli/boxes/mod.rs`.

## Closed

Fixed in `7ee39f1af`. `write::with_project`, called once in `write_run`, puts `--project <dir>` in the commands of the notes and refusals of every write verb, also when `lift_project` moved the flag. Tests: `the_next_command_of_an_add_names_the_project_the_call_was_given`, `with_project_names_it_in_the_notes_and_the_refusal_and_nowhere_else`. Four mutations, each killed. The views and `check` still print commands without the flag.
