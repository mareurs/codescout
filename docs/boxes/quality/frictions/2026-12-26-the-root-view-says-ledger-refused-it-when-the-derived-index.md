---
kind: entry
status: inbox
title: The root view says '<ledger> refused it' when the derived-index line is missing from .gitignore, and does not name the fix
created: 2026-12-26
entry_kind: friction
log:
- '2026-12-26 inbox created codescout:dccb64c1-06b5-49a7-8584-974c28ba712f'
severity: low
status_since: 2026-12-26
---

**What happens:** a hand-written ledger in a repository whose `.gitignore` does not hold the committed line `/.codescout/derived.db*`: a bare `codescout box` leaves the open entries of a gone session in scratch with the cause `residuals refused it`. The agent cannot tell what to fix. A repository with no ledger is fine: the skeleton line names the opt-in on each view.

**Seen:** 2026-12-26, end-to-end check of branch `feat/promote-ruling` (`880942d46`); the refusal is older than that branch by reading, not run on `experiments`.

**Proposal:** the automatic step passes on the cause of the refusal (the opt-in line), as the explicit `box add` does.
