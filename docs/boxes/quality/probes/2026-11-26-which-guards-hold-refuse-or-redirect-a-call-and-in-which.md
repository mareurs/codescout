---
kind: entry
status: live
title: Which guards hold, refuse or redirect a call, and in which class?
tags:
- probe
created: 2026-11-26
entry_kind: probe
log:
- '2026-11-26 live created codescout:7709ca50-4bd6-4cbc-8e55-c873bf6b95ba'
source: docs/PROBES.md, standalone scripts table
status_since: 2026-11-26
topics:
- hooks
---

**Measures:** **Every guard that holds, refuses or redirects a call, by class** (`ack`, `flag`, `activate`, `redirect`, `validation`): how many calls, how many sessions, calls per 10,000, how many held handles a later call redeemed, which overrides agents sent up front, and the refusals no registry row recognises. The registry `GATES` in the script is the one place a guard is described

**Run:** `python3 scripts/probe_ack_gates.py [--db PATH ... \| --all] [--since YYYY-MM-DD] [--split-at DATE] [--show GATE] [--json] [--self-test]`; its suite: `python3 -m unittest tests.test_probe_ack_gates`. The script stays where it is: `tests/test_probe_ack_gates.py` loads it by path; move it when no other session works on it.

**Know before you run it:** **A held call has outcome `success`, so an error-rate query never sees it: the probe reads the top-level `pending_ack` key of the answer, not a substring.** `redeemed` joins a held handle to a later call that sends it as `ack`, `command` or `path` in the same session, so it is a floor. A guard whose override the agent sends up front (`acknowledge_risk`, `force`, `overwrite`) never shows as held; those are counted apart and `read_file:force` mixes two meanings, so it is an upper bound for the `il1-read-symbol` gate. A server without `--debug` wrote no `input_json`, so up-front and redeemed counts are floors; the output prints how many gate rows lack it. The `cmd-rm` target buckets read substrings of the command and do not resolve a shell variable. Retention-swept. **`--split-at DATE` compares the rows before a date with those from it on, per gate and per 10,000 calls, and marks a gate SILENT when it had at least 5 rows before, none after, and the after regime has 20 or more calls. Run it before you trust a 30-day total: a default switch inside the window makes the total the sum of two regimes. The first version had no such split, and it described `cmd-rm` as live from 902 holds that all fall before `7ef24477e` (2026-11-21).** SILENT needs exactly zero after, so a gate that fell by 99% is not marked: `il3-pipe` went from 1,936 to 10 and `il3-shell-source` from 1,556 to 1 over the split of 2026-11-22. Read the per-10,000 columns, not only the flag. Checked once on 2026-11-26: `.codescout/usage.db` alone gave 346 `cmd-rm` holds, and `--all` over every database under `~/work` gave 448,982 calls in 24 s; the `ack` handle route of the write tools cannot be seen: a replay by handle is recorded as the stored original input plus the pinned `workspace`, never as an `ack` key, so the `redeemed` figure of `overwrite`, `read-only` and `shrink` is 0 by construction. **Not checked: whether a database of a worktree repeats rows of the main one.** The mutation probe was not run on its tests

**Row source:** [`scripts/probe_ack_gates.py`](../../../../scripts/probe_ack_gates.py)
