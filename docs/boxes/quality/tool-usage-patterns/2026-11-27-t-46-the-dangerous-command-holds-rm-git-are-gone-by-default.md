---
kind: entry
status: open
title: 'T-46: the dangerous-command holds (rm, git) are gone by default: 0 holds in 36,404 run_command calls on permissive-default binaries'
created: 2026-11-27
entry_kind: observation
log:
- '2026-11-27 open created codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
status_since: 2026-11-27
---

**Verdict:** no change. The holds on `rm --force/--recursive`, `git branch -D` and `git checkout -- .` are skipped under `GuardMode::Permissive` (`run_command_inner`, step 2), the default since `7ef24477e` (2026-11-21). The original question of this series (`rm -rf` on scratchpads) is answered by that default.

**Measured** (all `usage.db` under `~/work`, rows from 2026-11-21; `cmd_reason.py` parses the `pending_ack` key of the answer's text, not a substring):
- `run_command` calls: 36,404 on binaries that include `7ef24477e`, 4,299 on older ones.
- Holds: **0** on the first group; **15** on the second: `rm` with `--force` or `--recursive` 9, `rm` matched only inside a heredoc body 2, `git branch -D` 2, `git checkout -- .` 2. The parsing is checked by that control: it finds all 15 on older binaries.
- `probe_ack_gates.py --split-at 2026-11-21`: `cmd-rm` 891 before and 11 after, `cmd-git` 59 and 4, `cmd-other` 36 and 0.

**Do not repeat:** `output_json LIKE '%pending_ack%'` also matches this session's own scripts that print the word (it counted 27 + 27 holds that do not exist). `command_held` is 0 on old rows. Both are in the docstring of `docs/boxes/quality/probes/files/2026-11-26-which-guards-hold-refuse-or-redirect-a-call-and-in-which/probe_ack_gates.py`.

**Not measured:** how many commands ran that the hold would have stopped (a `rm -rf` of the wrong directory under `permissive`); that is the price of the default and is the operator's choice (`CODESCOUT_GUARDS`).

Session: 056cf764-1d6d-4f1f-96af-91404e71612b, 2026-11-27. Relates to [[T-38]], [[T-41]].
