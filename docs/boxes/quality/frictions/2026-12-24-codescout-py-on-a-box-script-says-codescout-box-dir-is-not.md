---
kind: entry
status: fixed-verified
title: codescout py on a box script says 'CODESCOUT_BOX_DIR is not set; run this script with codescout py, which sets it', but it was run with codescout py
closed: 2026-12-25
created: 2026-12-24
entry_kind: friction
friction_kind: other
log:
- '2026-12-24 inbox created codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
- '2026-12-25 inbox -> fixing codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
- '2026-12-25 fixing -> fixed-verified codescout:f42df70a-0593-4712-9136-c96c5b3e4928'
session: b892625b-8a92-4e23-915e-eaaea917e1f7
severity: low
status_since: 2026-12-25
tool: run_command
---

**Seen 2026-12-24:** `codescout py docs/boxes/quality/frictions/scripts/check.py` ended with exit 2 and that text. The remedy it names is the command that failed. `_environment` in `src/cli/py/codescout.py` uses one text for every variable, but the `CODESCOUT_BOX_*` ones are set only by `codescout box <key> <verb>`.

**Direction:** for a `CODESCOUT_BOX_*` name, say `run it as codescout box <box>/<collection> <verb>`.

## Now

Fixed by e9ab6dd9c and db8e3d295, merged in b4e6805cc, not in the installed build yet: a missing `CODESCOUT_BOX_*` variable now says "a script of a box runs as a verb: `codescout box <box>[/<collection>] <verb>`".

**Close when:** after the next `./scripts/rb.sh`, `codescout py docs/boxes/quality/frictions/scripts/check.py` answers with that text.

## Closed

Fixed by e9ab6dd9c and db8e3d295, merged in b4e6805cc, installed 2026-12-25 as 4b84adbdf.

Replayed on 4b84adbdf: `codescout py docs/boxes/quality/frictions/scripts/check.py` answers "CODESCOUT_BOX_KEY is not set; a script of a box runs as a verb: `codescout box <box>[/<collection>] <verb>`", exit 2.
