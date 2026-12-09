---
kind: entry
status: open
title: 'T-38: three redirect gates with no override are the most frequent refusals'
created: 2026-11-26
entry_kind: observation
log:
- '2026-11-26 open created codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
status_since: 2026-11-26
---

**Correction 2026-11-26.** `il3-pipe` and `il3-shell-source` are covered by `GuardMode`, and `permissive` became the default on 2026-11-21 (`7ef24477e`). Since 2026-11-22 they give 10 and 1 refusals (75,778 calls), against 1,945 and 1,536 over the 30 days. Only `il2-structural-edit` stays frequent: 312 refusals since 2026-11-22 (41.2 per 10,000). The verdict applies to `il2-structural-edit` alone.

**Tool:** `run_command` (IL-3: a pipe into a trimmer, shell access to a source file) and `edit_file` (IL-2: a structural edit).

**Session:** 056cf764-1d6d-4f1f-96af-91404e71612b, 2026-11-26. Instrument: `docs/boxes/quality/probes/files/2026-11-26-which-guards-hold-refuse-or-redirect-a-call-and-in-which/probe_ack_gates.py --all`.

**Verdict:** `debatable`. **Severity:** `medium`.

**Observed.** `il3-pipe` 1,945 refusals in 481 sessions, `il3-shell-source` 1,536 in 351, `il2-structural-edit` 1,377 in 399. None has an override: the hint gives another route. Together they exceed every `ack` and `flag` gate. `docs/boxes/quality/probes/files/2026-11-26-which-guard-change-would-unblock-each-command-the-il-3-gate/probe_il3_refusals.py` held a baseline on 2026-08-27 of 82.6% correctly blocked; this probe does not judge whether a block was right.

**Ideal.** Run `docs/boxes/quality/probes/files/2026-11-26-which-guard-change-would-unblock-each-command-the-il-3-gate/probe_il3_refusals.py` on the 2026-11 population, and judge each of the three gates by the share of its refusals that a guard change would unblock. A redirect that is right 80% of the time costs a turn for each of the other 20%.

**Prompt gap.** None measured.
