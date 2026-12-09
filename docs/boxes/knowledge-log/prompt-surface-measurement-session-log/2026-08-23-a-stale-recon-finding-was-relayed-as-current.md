---
kind: entry
status: done
title: A stale recon finding was relayed as current
closed: 2026-08-23
created: 2026-08-23
entry_kind: friction
status_since: 2026-08-23
archived: 2026-12-01
---

## F-5 — A stale recon finding was relayed as current

**Valid:** invariant
**Status:** fixed

**Observed:** a recon agent reported at ~19:00 that the eval harness could not run
— no `.venv`, no `~/.prompt-tdd`. That was relayed to the user as the current
blocker. Both had been created by the *build* agent at 19:45, 45 minutes later and
in the same workflow.

**Root cause:** a workflow's phases observe the world at different times, and a
recon finding about mutable environment state has a shelf life measured in
minutes. Findings about *code* survive the run; findings about *environment* may
not.

**Rule:** before relaying any environment claim from an earlier phase, re-check it.
A one-command `ls` would have prevented this.

**Index row:** | F-5 | A stale recon finding was relayed as current | fixed |
