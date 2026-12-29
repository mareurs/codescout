---
kind: entry
status: done
title: 'Question for the operator: which old snapper snapshots of /home on the desktop may go'
closed: 2026-12-29
created: 2026-12-29
entry_kind: residual
log:
- '2026-12-29 open created codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
- '2026-12-29 open -> done codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
status_since: 2026-12-29
---

**Decide:** which snapshots of `/home` (and of `/`) to delete, and whether `snapper-cleanup.timer` is turned on.

**Seen 2026-12-29:** snapper has the configs `home` and `root`, and all its timers are disabled. `/home/.snapshots` last changed on 2026-11-08, so what is in it is older than that and nothing removes it. A snapshot keeps the space of files that were deleted later. How many there are and how much they hold is not known: reading them needs root.

- **Recommended:** look first with `sudo snapper -c home list` and `sudo btrfs filesystem du -s /home/.snapshots/*/snapshot`. If no snapshot is wanted, delete them and turn the cleanup timer on.
- **Or:** leave them. The disk is 70% full with 555 GB free, so nothing is urgent.

**Their yes starts:** the deletion of the numbers they name. A deleted snapshot does not come back.

**What stops it:** root, and only the operator knows whether a snapshot is still wanted as a backup.

## Closed

Read as root on 2026-12-29 (the operator allowed sudo): there is no snapshot. `snapper list` shows only the entry 0 (current) for `home` and `root`, and `btrfs subvolume list -s /` is empty. `/home/.snapshots/2842` and `/.snapshots/3135` are empty folders from 2026-11-08. The guess that old snapshots hold space was wrong. Nothing was deleted or changed.
