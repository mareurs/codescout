---
kind: entry
status: open
title: 'T-45: the write-outside-root hold stays; the way to widen it is the operator''s extra_write_roots, which has no global form'
created: 2026-11-27
entry_kind: observation
log:
- '2026-11-27 open created codescout:056cf764-1d6d-4f1f-96af-91404e71612b'
status_since: 2026-11-27
---

**Verdict:** no code change in the hold. The text the agent reads (`nothing was written: '<path>' is outside the project root`, with `<tool>(path="@ack_…")` to write and approve the directory until the project is next activated) names the natural remedy and nothing the agent cannot do. Naming `extra_write_roots` there would cost tokens and point the agent at a key its write tools cannot change.

**Measured** (all `usage.db` under `~/work`, rows from 2026-11-21; `probe_ack_gates.py --json`, `wor_paths.py` attached): 40 holds in 22 sessions, 4.3 per 10k calls (`create_file` 24, `edit_file` 16); 25 redeemed through the handle. Targets: 18 under `~/work` (another repo, absolute path), 9 under `~/.claude*`, 9 in `/dev/shm`, 2 in `/tmp`, 2 `/dev/null`.

**What was done instead (operator, 2026-11-27):** the operator's knob `[security] extra_write_roots` in each `.codescout/project.toml` now lists `/dev/shm`, `/tmp` and `/home/marius/work` in 68 projects (`add_roots.py` attached: parses and re-parses each file, changes nothing else). A write to a path in `/dev/shm` and one under `~/work`, both with a pin, passed with no handle in the same session, so a reload applies the roots.

**Found while doing it (open):** `GlobalSecuritySection` (`src/config/global.rs`) has no `extra_write_roots`; only `shell_command_mode`, `shell_dangerous_patterns`, `file_write_enabled`, `max_index_bytes`, `indexing_enabled`. So the same list had to go into 68 files and a new project starts without it. The write tools refuse an edit of `[security]` by design (`src/config/protected_files.rs`), so the edit was made through the shell on the operator's explicit request.

**Not measured:** how many of the 18 cross-repo writes were intended; whether a wide root (`~/work`) hides a wrong-project write that the hold used to catch.

Session: 056cf764-1d6d-4f1f-96af-91404e71612b, 2026-11-27. Relates to [[T-38]].
