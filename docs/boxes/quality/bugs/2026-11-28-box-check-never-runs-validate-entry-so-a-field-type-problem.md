---
kind: entry
status: fixed
title: box check never runs validate_entry, so a field-type problem (a wrong enum, number or date value) is not reported by box check
closed: 2026-11-29
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
- '2026-11-29 open -> fixed codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
severity: medium
status_since: 2026-11-29
---

**What happened:** `findings()` in `src/cli/boxes/check.rs` (~line 287) never calls `validate_entry`. Only the lifecycle `checks.rs` path and the write gate run it. On an enum-only box, an entry with `sev: bogus` gives "no findings" from `codescout box check`. The same holds for a `number` or `date` field with a wrong-shaped value, which `rank` then treats as missing.

**Expected:** `box check` reports the field-type problem as it reports a ref problem.

**Found by:** the final review of part 3a (rank by time and statistic); confirmed with the base binary. Not caused by that work.

## Closed

Fixed by field_problems in src/cli/boxes/check.rs, called from findings(): box check now reports a field of the wrong type (enum, number, date) or one the readme does not declare, one line per entry. Commit a8cf98aac, patch-id 3dc49232e9bd, on experiments. Test: a_field_value_of_the_wrong_type_is_a_finding. Verified 2026-11-29: cli::boxes 1080 passed, cli::boxes::check 72 passed after the rebase, fmt and clippy clean, and box check on 8 real boxes of this repo gives no new finding. The edit was left uncommitted by a Copilot session (dfb2bc89) that had exited.
