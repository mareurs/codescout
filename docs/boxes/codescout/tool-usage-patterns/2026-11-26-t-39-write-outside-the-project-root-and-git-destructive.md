---
kind: entry
status: open
title: 'T-39: write outside the project root and git destructive commands: the ack is used'
created: 2026-11-26
entry_kind: observation
log:
- '2026-11-26 open created codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
status_since: 2026-11-26
---

**Correction 2026-11-26.** The `cmd-git` figures (63 holds, 51 redeemed) come from before `permissive` became the default on 2026-11-21 (`7ef24477e`); since 2026-11-22 the probe finds 0. Only the `write-outside-root` figures are current: 39 holds since 2026-11-22, 24 redeemed (62%).

**Tool:** `create_file`/`edit_file` outside the project root (`@ack_*` or `approve_write`), and `run_command` with `git reset --hard`, `git branch -D`, `git checkout -- .`, `git clean -f`.

**Session:** 056cf764-1d6d-4f1f-96af-91404e71612b, 2026-11-26. Instrument: `docs/boxes/quality/probes/files/2026-11-26-which-guards-hold-refuse-or-redirect-a-call-and-in-which/probe_ack_gates.py --all`.

**Verdict:** `legitimate`. **Severity:** `low`.

**Observed.** `write-outside-root`: 296 holds, 231 redeemed (78%), 121 sessions. `cmd-git`: 63 holds, 51 redeemed (81%), 41 sessions. The agent reads the hold and confirms it in most cases, and in the rest it chooses another route. The redemption rate is a floor: handles redeemed after the retention sweep read as not redeemed.

**Ideal.** Keep both gates. The prompt can state that they exist; the data gives no reason to loosen them.

**Prompt gap.** None.
