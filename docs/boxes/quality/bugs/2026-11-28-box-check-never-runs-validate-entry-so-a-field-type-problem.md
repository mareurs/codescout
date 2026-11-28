---
kind: entry
status: open
title: box check never runs validate_entry, so a field-type problem (a wrong enum, number or date value) is not reported by box check
created: 2026-11-28
entry_kind: bug
log:
- '2026-11-28 open created codescout:956feba5-1f1c-4deb-ad8f-b7a718466dd4'
severity: medium
status_since: 2026-11-28
---

**What happened:** `findings()` in `src/cli/boxes/check.rs` (~line 287) never calls `validate_entry`. Only the lifecycle `checks.rs` path and the write gate run it. On an enum-only box, an entry with `sev: bogus` gives "no findings" from `codescout box check`. The same holds for a `number` or `date` field with a wrong-shaped value, which `rank` then treats as missing.

**Expected:** `box check` reports the field-type problem as it reports a ref problem.

**Found by:** the final review of part 3a (rank by time and statistic); confirmed with the base binary. Not caused by that work.
