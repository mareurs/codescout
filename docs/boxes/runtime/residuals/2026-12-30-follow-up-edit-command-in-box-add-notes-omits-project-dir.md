---
kind: entry
status: open
title: Follow-up edit command in box add notes omits --project <dir> when the add used --project
claimed_by: 9bb52739
created: 2026-12-30
direction: box
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: box-add-template-note-and-commit-subdir
status_since: 2026-12-30
---

Identified during `box-add-template-note-and-commit-subdir` (`12c9edc87`): the follow-up `codescout box <box> edit <entry> ...` command printed in `box add` notes omits `--project <dir>` when the `add` call itself passed `--project <dir>`.

**Next step:** Thread the `--project` flag into the note builders via `src/cli/boxes/mod.rs`.
