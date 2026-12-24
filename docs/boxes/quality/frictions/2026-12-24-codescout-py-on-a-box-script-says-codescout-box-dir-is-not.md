---
kind: entry
status: inbox
title: codescout py on a box script says 'CODESCOUT_BOX_DIR is not set; run this script with codescout py, which sets it', but it was run with codescout py
created: 2026-12-24
entry_kind: friction
friction_kind: other
log:
- '2026-12-24 inbox created codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
session: b892625b-8a92-4e23-915e-eaaea917e1f7
severity: low
status_since: 2026-12-24
tool: run_command
---

**Seen 2026-12-24:** `codescout py docs/boxes/quality/frictions/scripts/check.py` ended with exit 2 and that text. The remedy it names is the command that failed. `_environment` in `src/cli/py/codescout.py` uses one text for every variable, but the `CODESCOUT_BOX_*` ones are set only by `codescout box <key> <verb>`.

**Direction:** for a `CODESCOUT_BOX_*` name, say `run it as codescout box <box>/<collection> <verb>`.
