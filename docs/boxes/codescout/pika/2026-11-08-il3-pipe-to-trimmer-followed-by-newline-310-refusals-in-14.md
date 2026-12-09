---
kind: entry
status: open
title: 'IL3 pipe-to-trimmer followed by `&&` / `;` / newline: 310 refusals in 14 days, the largest recoverable-error family'
created: 2026-11-08
entry_kind: friction
status_since: 2026-11-08
---

### U-53 — IL3 pipe-to-trimmer followed by `&&` / `;` / newline: 310 refusals in 14 days, the largest recoverable-error family

**Valid:** dated 2026-11-08

**When:** Pika audit, window 2026-10-25..2026-11-08, `usage.db` `tool_calls`, `outcome='recoverable_error'`, `err_family='il3_pipe_to_trimmer'`.

**Pattern (Iron Law 3):** a bounded pipe to a log trimmer (`| head -3`, `| tail`) followed by more commands in the same call. The gate refuses it. Related: [[codescout-pika:U-48]] (n=1 replication of the same habit).

**Tool called:** `run_command`, e.g. `git add ... && git commit ... && git log --oneline | head -3 && git status` and `ls -d .git a.txt ...; echo ---; git --git-dir=.git log --oneline 2>&1 | ...`.

**Should have called:** one plain pipeline per call, or run the command bare and query the `@cmd_*` buffer with `grep`.

**Whistle delivered:** yes, a refusal (`recoverable_error`), obeyed on the next call. The substrate already blocks; the model still slips.

**Recurrence:** 310 refusals in the window (185 in the last 7 days per `pika_observations` id 11), 718 lifetime. Not a violation count: 3206 piped `run_command` successes in the window are spliced captures and are allowed.

**Severity:** high by volume, low per instance (one wasted round-trip, no wrong output).

**Status:** open. Proposed hint, not a new block: [[codescout-pika:H-15]] (also covers [[codescout-pika:U-54]]).
