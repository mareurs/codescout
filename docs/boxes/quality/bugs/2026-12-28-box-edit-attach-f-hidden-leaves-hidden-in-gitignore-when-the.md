---
kind: entry
status: fixed
title: box edit --attach F --hidden leaves .hidden/ in .gitignore when the edit is refused
closed: 2026-12-28
created: 2026-12-28
entry_kind: bug
log:
- '2026-12-28 open created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
- '2026-12-28 open -> fixed codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
severity: low
status_since: 2026-12-28
---

**What happens:** `codescout box <key> edit <entry> --title T2 --old <absent text> --new x --attach F --hidden` is refused with exit 2, but `.hidden/` stays added to `.gitignore`, and that change is committed. An undeclared field gives the same. The answer does say so.

**Seen:** a review ran it on a binary built from `6a54012fe`; a body-only call on a binary from `70e822037` does the same. Without `--hidden`, no refused call that was run changed `.gitignore`.

**Cause:** `prepare_hidden` runs before the checks of the entry.

**Wanted:** a refused edit changes no file: prepare the hidden folder after the entry checks pass.

## Closed

Fixed on fix/box-edit-attach-stdin-hidden (0ae9d68e3, d75ece85f, 83be28f73, ef6953adf; Opus r4 APPROVE; merged into experiments). Added read-only check_hidden (evaluating git check-ignore in a scratch repo with full GIT_REDIRECTING_ENV scrubbing) before entry validation and deferred prepare_hidden until after entry checks and writes pass in both box edit and box add, plus HiddenError propagation for post-write failures. Verified with 1,983 cli::boxes:: + 10 cli_box + 31 doc_tool_refs tests.
