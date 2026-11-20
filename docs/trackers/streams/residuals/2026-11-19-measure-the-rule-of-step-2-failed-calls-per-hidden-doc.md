---
kind: entry
status: open
title: 'Measure the rule of step 2: failed calls per hidden doc action, MCP and call:doc, 14 days after a rebuilt binary runs'
created: 2026-11-19
direction: memory-and-surface
entry_kind: residual
log:
- '2026-11-19 open created codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
source: docs/trackers/ledgers/horizon/2026-11-18-project-2-goes-in-steps-and-the-door-records-usage-first.md
status_since: 2026-11-19
---

The rule behind step 2: the nine actions with at most 3 calls in 14 days leave the advertised list; the measure of the rule is how many calls to them fail or are refused afterwards. The measure starts when a rebuilt binary (step 2 and the door rows of step 1) is the one that agents run.

**Clock (set 2026-11-19):** `target/release/codescout`, which `~/.cargo/bin/codescout` links to, has the mtime 2026-11-19 20:05 (+0200), after step 2 landed at `1ac4fdc95`. A peer session reports that this build advertises nine `doc` actions over stdio. Day 14 is **2026-12-03**. A session that started before 20:05, or has not run `/mcp` since, still holds the old list, so count rows by time from 20:05 on and say in the measurement how many root sessions started after it.

**What closes it:** 14 days after the rebuild, count per hidden action the failed rows in `usage.db` (`tool_name` `doc` for MCP, `call:doc` for the door) and the calls that succeeded; compare with the pre-step-2 rate (at most 3 calls in 14 days each). Use `.codescout/scripts/residuals/measure-usage.py` once it reports the door apart (it waits for session `305b2f32`). File the numbers as a measurement with the instrument's blind spot (root sessions vs ids, see `docs/PROBES.md`).

**Instrument limit:** a model that never learns an action exists does not fail on it; it simply does not call it, so a low failure count is not proof that the action was not needed.
