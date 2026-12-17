---
kind: entry
status: done
title: A plugin test that pins how many files `trackers apply` touches goes red when codescout changes what apply touches
closed: 2026-12-17
created: 2026-11-23
entry_kind: lesson
log:
- '2026-11-23 open created codescout:aac04bfc-277b-441d-9a77-fb82cd05d632'
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

**What happened (2026-11-23):** `codescout-companion/skills/migrating-trackers/migrating-trackers.test.sh` in claude-plugins ended `89 passed, 1 failed` against the current binary. The case "names file holds the six paths" got 5 paths. The claude-plugins `./tests/run-all.sh`, which `release.sh` runs first, stopped on it. Another session filed it as [[2026-11-23-claude-plugins-migrating-trackers-test-sh-is-red-against-the]] with the cause unknown.

**Cause (verified by running `apply` on the fixture):** codescout commits `970827aa6` (apply, 2026-11-22) and `8d0deb18b` (inventory, 2026-11-23) make `sidecar = "retire"` delete only a sidecar that the source declares with `expects_augmentation:`, not the one its derived name gives (see [[2026-11-22-rel-path-for-is-not-injective-so-two-documents-can-share-one]]). The fixture's `docs/trackers/demo-log.md` does not declare its sidecar, so the sidecar stays, and `apply` reports 4 written + 1 deleted = 5 paths. Neither side is a codescout bug: the binary change was deliberate, and the literal 6 in the test was stale.

**Lesson:** a test of the skill's Step 8 (names file by `jq`, stage and commit by pathspec) must not pin how many files `apply` touches. That is the contract of `apply`, and codescout tests it itself (`apply_writes_the_collection_and_deletes_the_source`). The claude-plugins test now derives the count from the apply JSON, `unique(written + deleted + already_applied)`. Result: 90 passed, 0 failed, with `~/.cargo/bin/codescout` and with the self-bin. The change is in the claude-plugins working tree (2026-11-23), not committed.

## Closed

Swept 2026-12-17. migrating-trackers.test.sh:420 derives the expected count from the apply JSON, so the test no longer pins a number.
