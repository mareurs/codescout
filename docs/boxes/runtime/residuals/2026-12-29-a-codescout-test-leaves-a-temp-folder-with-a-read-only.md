---
kind: entry
status: done
title: A codescout test leaves a temp folder with a read-only .codescout, and systemd-tmpfiles then fails every day
closed: 2026-12-29
created: 2026-12-29
entry_kind: residual
log:
- '2026-12-29 open created codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
- '2026-12-29 open -> done codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
status_since: 2026-12-29
---

On 2026-12-29 the first run of `systemd-tmpfiles-clean.service` (user) on the desktop removed about 1.27 million old entries from `~/.cache/cc-tmp`, but ended with status 73. The cause: 10 folders `.tmpXXXXXX/.codescout/` (`write.lock`, `private-memories`) from November and December without the write permission, and one `.tmpGQsDf1/sub` with mode 000 (`target.py`). They were removed by hand and the next run passed.

- Not checked: which test makes them, and whether it still does. A test that ends on a panic or a kill before it restores the mode is the likely source.
- Look at `systemctl --user status systemd-tmpfiles-clean.service` after 2027-01-05. If it fails again, take the folder names from the journal ("Failed to remove") and find the test.

## Closed

Measured on 2026-12-29: a full `cargo test --lib` run on ab6bfdf3d with a private TMPDIR left 14 `.tmp*` items and no folder without the write permission (4 files with mode 444, which a delete of the folder does not mind). So a run that ends by itself restores the modes; the 11 folders came from runs that were stopped, or from older code. The agents of the desktop now use `/tmp` for TMPDIR, so test folders no longer reach `~/.cache/cc-tmp`. The daily cleanup passed on its last run (status 0).

In the same run 8 tests of `run_command::attribution` failed ("python3 is present but the engine said nothing") at a mean load of about 70. Alone they pass 45 of 45 in `/tmp`, a private folder in `/tmp`, `/dev/shm` and on disk, so the folder is not the cause. The worktree `flaky-load-tests` of another session works on tests of this kind.
