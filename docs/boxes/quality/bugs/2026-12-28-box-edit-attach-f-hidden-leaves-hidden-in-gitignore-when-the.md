---
kind: entry
status: open
title: box edit --attach F --hidden leaves .hidden/ in .gitignore when the edit is refused
created: 2026-12-28
entry_kind: bug
log:
- '2026-12-28 open created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
severity: low
status_since: 2026-12-28
---

**What happens:** `codescout box <key> edit <entry> --title T2 --old <absent text> --new x --attach F --hidden` is refused with exit 2, but `.hidden/` stays added to `.gitignore`, and that change is committed. An undeclared field gives the same. The answer does say so.

**Seen:** a review ran it on a binary built from `6a54012fe`; a body-only call on a binary from `70e822037` does the same. Without `--hidden`, no refused call that was run changed `.gitignore`.

**Cause:** `prepare_hidden` runs before the checks of the entry.

**Wanted:** a refused edit changes no file: prepare the hidden folder after the entry checks pass.
