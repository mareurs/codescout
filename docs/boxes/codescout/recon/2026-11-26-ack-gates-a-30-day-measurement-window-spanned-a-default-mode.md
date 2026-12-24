---
kind: entry
status: done
title: 'ack-gates: a 30-day measurement window spanned a default-mode switch and a plan was built on it'
closed: 2026-12-24
created: 2026-11-26
entry_kind: friction
log:
- '2026-11-26 open created codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** I measured the ack gates over every `usage.db` (30 days, 448,982 calls) and planned to exempt temp targets from the `rm` gate (T-35). The plan assumed the gate fires today. In code it does not by default: `GuardMode::from_env_value` maps unset to `Permissive` (`src/util/path_security.rs:95-122`), and `7ef24477e` (2026-11-21) made that the edge default. `--since 2026-11-22` (75,778 calls) shows 0 `cmd-rm`, `cmd-git` and `cmd-other` holds, and `il3-pipe` fell from 1,945 to 10. The 30-day totals were the sum of two regimes.

**What I did:** Read the code and a per-day query before building anything. Added a correction to T-35, T-38 and T-39 (`fe14cb2be`), and dropped the plan for the `rm` exemption. Found by reading `GuardMode`, not by the probe: it has no time axis and printed 901 `cmd-rm` holds with full confidence.

**Worth keeping:** A count over a window must name the regime of its first and last day. Before a plan rests on a gate count, ask what changed in the window: `git log -S` on the gate's switch, then `--since` after it. The next change to `docs/boxes/quality/probes/files/2026-11-26-which-guards-hold-refuse-or-redirect-a-call-and-in-which/probe_ack_gates.py` is a split by regime, so a gate with zero rows after a date warns by itself.

## Closed

The work it describes has ended. The probe now splits by regime. (docs/boxes/quality/probes/files/2026-11-26-which-guards-.../probe_ack_gates.py:277 split_from)
