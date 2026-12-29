---
kind: entry
status: open
title: Worktrees with a slot-pool.sh older than ddb72921d empty the incremental RAM slots 1 to 4 on the desktop
created: 2026-12-28
entry_kind: residual
log:
- '2026-12-28 open created codescout:e8ce5bac-be54-4db2-9bf8-308aa94c9c49'
status_since: 2026-12-28
---

**What:** since ddb72921d (2026-12-28) RAM slots 1 to `CODESCOUT_GATE_RAM_INCR_SLOTS` (4 on the desktop) leave `CARGO_INCREMENTAL` unset. An older `scripts/slot-pool.sh` exports `CARGO_INCREMENTAL=0` in every RAM slot, so an unnamed lease from such a worktree finds other build settings in the slot and empties it (`slot_reset_on_settings_change`). A lease with the new script does the same to a slot that the old one built. The cost is a cold build, not a wrong result. Read from the code; no such case was observed.

**Which (checked 2026-12-28, no `ram_slot_order` in the script):** `.worktrees/` box-across-branches, cross-repo-citations, hook-moved-links, loaded-wtr, measures-box, nested-collections, search-hint, search-noise; three Codex worktrees (3782, 3ae2, ccd9); `codescout.worktrees/mutation-slot-0`.

**Also since 2026-12-29 (8a29eca44, 76fdba0d3):** a worktree without `ram_lease_wait` goes to the disk pool at once when the RAM tier is busy, instead of waiting up to 5 minutes, and does not reserve memory for the held slots.

**Checked again 2026-12-29 12:45:** the old script is in `.worktrees/` box-across-branches, cross-repo-citations, hook-moved-links, loaded-wtr, measures-box, nested-collections, search-hint, search-noise, and in the three Codex worktrees. `mutation-slot-0` has the new one. Two more changes of 2026-12-29 are missing there: the defaults from the memory of the machine (8a2c04fda; without the lines in `gate-pool.env` such a worktree falls to 2 slots) and the RAM builds of `mutation-probe.sh` (ce5261936; also not yet in box-flush-open-cap, flaky-load-tests, memory-delete-store-warning, migrate-memories-parent-walk, search-doc-chunk-context).

**Fix:** each worktree that still builds takes `experiments`. No notice was sent to the peer sessions.

**Done when:** every worktree that still builds has `ram_slot_order` in `scripts/slot-pool.sh`, or is removed.
