---
kind: entry
status: done
title: 'gate-slots: a new pool rule that empties a slot broke 22 older tests that fill a slot by hand'
closed: 2026-12-24
created: 2026-12-15
entry_kind: friction
log:
- '2026-12-15 open created codescout:0156d842-1900-4c26-aa21-990727c3e47e'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** I added `slot_reset_on_settings_change` to `lease_gate_target`. It empties a slot that holds files and has no build-settings record. The plan was to test only the new section AG. The full `tests/gate-slot.sh` then failed 22 cases in sections G, I, J, L, P, R, AA and AC. Each of them fills a slot with fixtures and checks another rule (ceiling, build-script eviction, budget), and the new rule emptied the fixtures first.

**What I did:** I kept the rule, because a slot with content and no record is exactly what an older version leaves. I added `prestamp_slots` in `run_gate` and `run_with`, so a fixture slot is one that was built under the lease's own settings. AG sets `NO_PRESTAMP=1`. Result: 734 passed, 0 failed, then the full gate was green.

**Worth keeping:** a rule that acts on every lease reaches every fixture that pre-fills a pool. Run the whole `tests/gate-slot.sh` right after the first green of the new section, not only the section.

## Closed

The work it describes has ended. Fixtures were fixed; comment explains. (tests/gate-slot.sh:166 prestamp_slots)
