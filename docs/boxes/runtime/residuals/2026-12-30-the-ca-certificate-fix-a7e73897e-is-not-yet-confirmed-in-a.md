---
kind: entry
status: open
title: The CA certificate fix a7e73897e is not yet confirmed in a real run of the sandboxed helper agent
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:46cdbba8-110b-45da-857b-94a43c02f8ca'
status_since: 2026-12-30
---

**Open:** the release binary of 2026-12-30 17:26 (`438a850ba`) answers `initialize` and a `symbols` call in a rebuilt copy of the agent's bwrap sandbox. No real run of the agent has happened since, by the journal of its systemd user units at the time of filing.

**What stops it:** a real run is started by the operator and uses their model account.

**Closes when:** after the next real run, `coredumpctl list codescout --since "2026-12-30 17:26"` shows no core from its unit, and its transcript holds a codescout call that was answered. If it fails, reopen [[quality/bugs/2026-12-30-codescout-start-aborts-when-the-system-has-no-ca]].
