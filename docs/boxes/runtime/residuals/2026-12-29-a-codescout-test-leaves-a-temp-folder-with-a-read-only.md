---
kind: entry
status: open
title: A codescout test leaves a temp folder with a read-only .codescout, and systemd-tmpfiles then fails every day
created: 2026-12-29
entry_kind: residual
log:
- '2026-12-29 open created codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
status_since: 2026-12-29
---

On 2026-12-29 the first run of `systemd-tmpfiles-clean.service` (user) on the desktop removed about 1.27 million old entries from `~/.cache/cc-tmp`, but ended with status 73. The cause: 10 folders `.tmpXXXXXX/.codescout/` (`write.lock`, `private-memories`) from November and December without the write permission, and one `.tmpGQsDf1/sub` with mode 000 (`target.py`). They were removed by hand and the next run passed.

- Not checked: which test makes them, and whether it still does. A test that ends on a panic or a kill before it restores the mode is the likely source.
- Look at `systemctl --user status systemd-tmpfiles-clean.service` after 2027-01-05. If it fails again, take the folder names from the journal ("Failed to remove") and find the test.
