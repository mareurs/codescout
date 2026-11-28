---
kind: entry
status: open
title: 'IL3 shell on source files (`sed -n`, `awk`) through `run_command`: 220 refusals in 14 days'
created: 2026-11-08
entry_kind: friction
status_since: 2026-11-08
---

### U-54 — IL3 shell on source files (`sed -n`, `awk`) through `run_command`: 220 refusals in 14 days

**Valid:** dated 2026-11-08

**When:** Pika audit, window 2026-10-25..2026-11-08, `err_family='il3_shell_on_source'`.

**Pattern (Iron Law 3, "shell on source files is blocked"):** reading or slicing source or scripts with shell tools instead of codescout readers.

**Tool called:** `run_command`, e.g. `sed -n '1,60p' scripts/pre-push-foreign-session-guard.sh` and `awk 'NR>=1590 && NR<=2040 && (/return /||...) {print NR": "$0}' src/server.rs`.

**Should have called:** `read_file(path, start_line, end_line)` for a range, `symbols(name, include_body=true)` for a body, `grep` for a pattern.

**Whistle delivered:** yes, a refusal, obeyed on the next call.

**Recurrence:** 220 in the window (109 in the last 7 days per `pika_observations` id 12); my re-query counted 221 because one row arrived after the snapshot. 480 lifetime.

**Severity:** high by volume, low per instance.

**Status:** open. Grouped with [[pika-pika:U-53]] (pipe-to-trimmer) under [[codescout-usage-hookify:H-15]] (warn hint).
