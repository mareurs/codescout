---
kind: entry
status: open
title: 'T-35: rm -r/-f held for an ack: 76% of the holds target a scratchpad or a tmp dir'
created: 2026-11-26
entry_kind: observation
log:
- '2026-11-26 open created codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
status_since: 2026-11-26
---

**Correction 2026-11-26.** The holds below all fall before 2026-11-22. `7ef24477e` (2026-11-21) made `permissive` the default, and in that mode the built-in dangerous-command patterns do not apply. `probe_ack_gates.py --all --since 2026-11-22` (75,778 calls) shows 0 `cmd-rm`, 0 `cmd-git` and 0 `cmd-other` holds. The figures describe `CODESCOUT_GUARDS=strict` and the older default. The exemption below matters only for a session that opts into `strict`, or for a project pattern in `security.shell_dangerous_patterns`.

**Tool:** `run_command("rm -rf <path>")`, held by the dangerous-command gate (`pending_ack`, answer `@ack_*`).

**Session:** 056cf764-1d6d-4f1f-96af-91404e71612b, 2026-11-26. Instrument: `docs/boxes/quality/probes/files/2026-11-26-which-guards-hold-refuse-or-redirect-a-call-and-in-which/probe_ack_gates.py --all` (d97eef558).

**Verdict:** `wrong-tool`. **Severity:** `medium`.

**Observed.** 901 holds in 448,982 calls (20.1 per 10,000) in 267 sessions, over every `usage.db` under `~/work`. 582 holds were redeemed (65%). 3,195 `run_command` calls carried `acknowledge_risk=true` up front, so the gate never showed for them. Target buckets, read as substrings of the command: scratchpad 482, tmp 202, other 147, worktree 52, target 12, `.codescout` 6. So 684 of 901 (76%) delete under a scratchpad or a tmp dir. Not verified: where the strict mode of these sessions comes from; the tool text says the default is `permissive`.

**Ideal.** The gate lets `rm -r` and `rm -f` pass when the target resolves under the session scratchpad, `/tmp`, `/var/tmp`, `/dev/shm` or the own build `target/`, and holds the rest. The buckets read the command text and do not resolve a shell variable, so a command such as `D=$(mktemp -d); rm -rf "$D"` needs the gate to expand the variable, or it stays held.

**Prompt gap.** None measured. The fix is in the gate, not in the prompt.
