---
kind: entry
status: fixed
title: cli_box core_promote_of_an_entry_filed_today pins the date 2026-11-23, so it fails on every later day
closed: 2026-11-24
created: 2026-11-24
entry_kind: bug
log:
- '2026-11-24 open created codescout:be5c3984-2bd4-45c8-897a-3b17ba6e951e'
- '2026-11-24 open -> fixed codescout:b93b94fc-25c1-47de-aa74-0d437673c264'
status_since: 2026-11-24
---

**Summary:** `tests/cli_box.rs:4297` asserts the promoted entry's key is `2026-11-23-cache-rule-from-notes`. The key takes today's date, so the test is red in the lean and default lanes from 2026-11-24 on, for every session that runs the gate.

**Symptom:** `assertion left == right failed: 2026-11-24-cache-rule-from-notes` / `left: "2026-11-24-cache-rule-from-notes"` / `right: "2026-11-23-cache-rule-from-notes"` (gate run 2026-11-24, both Rust lanes).

**Reproduction:** at bf44412a9 plus unrelated prompt edits: `./scripts/gate.sh`, or `cargo nextest run --test cli_box core_promote_of_an_entry_filed_today`.

**Root cause:** the literal date at `tests/cli_box.rs:4297`, from b70a06a51 (2026-11-23 23:44 +0200).

**Evidence:** the gate's GATE FAILURES block: `lean: FAIL codescout::cli_box core_promote_of_an_entry_filed_today_retitles_the_target_and_says_so` and the same for `default`.

**Fix:** not made. Build the expected key from today's date as the code under test does, or inject a fixed clock.

**Tests added:** none.

**Resume:** replace the literal with the computed date.

## Fix provenance

- **SHA:** `80b659076a28b3f02fbde3ab1f4ccd05a374c4b0` (`experiments`)
- **patch-id:** `5330c9cef00d70c863fb815f859283218d9beb6d`

## Closed

Fixed by 80b659076 (a peer session, on experiments): the expected key is built from the source key the fixture returns, so the test needs no clock. An equivalent fix of this session (the same idea, `{day}-cache-rule-from-notes` read from the source key) was dropped at the rebase onto experiments in favour of it. The test passes on the rebased branch (gate 2026-11-24, lean and default lanes green).
