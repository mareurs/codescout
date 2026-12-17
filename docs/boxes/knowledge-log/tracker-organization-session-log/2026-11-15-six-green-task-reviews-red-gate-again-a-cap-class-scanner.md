---
kind: entry
status: done
title: 'Six green task reviews, red gate again: a cap-class scanner flagged KEY_HOT_CAP, the second test that only the full gate runs'
closed: 2026-12-17
created: 2026-11-15
entry_kind: friction
log:
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-6 — Six green task reviews, red gate again: a cap-class scanner flagged KEY_HOT_CAP, the second test that only the full gate runs

**Valid:** dated 2026-11-15

**Observed:** The collection hot view branch (plan `docs/superpowers/plans/2026-11-15-collection-hot-view.md`) ran six independent Opus task reviews, all green. The first full gate (`./scripts/gate.sh`) on head `8d9b3402b` was red in both Rust lanes: `tests/result_caps.rs every_cap_constant_is_classified` — `src/librarian/lifecycle/schema.rs:159 KEY_HOT_CAP — no cap-class annotation`. A scanner over every constant in the repository wants a `// cap-class: RESULT_CAP …` or `// cap-class: NOT_A_CAP — <reason>` line on a constant whose name looks like a cap. `KEY_HOT_CAP` is the name of a readme key, not a bound. Python (1836), fmt and clippy were green.

**Cost:** One red gate run (7 minutes) and a place in the single fix wave. No wrong code shipped: the gate caught it before the landing. Same class as [[knowledge-log-tracker-organization-session-log:F-4]] (the read-door scanner): a check that only the full gate runs, which no per-task review or per-task test command exercises.

**Fix:** One annotation line (fix wave, `356803a85`). The structural gap stays: per-task reviews run no suite. A task that adds a constant, a file read or an `OpenOptions` should run `scripts/with-slot.sh cargo test --test result_caps` and the read-door test before its review.

**Rests on:** gate output `@bg_00000032` of 2026-11-15 (lean and default lanes, one failure each); the green re-run `GATE EXITS FMT=0 CLIPPY=0 LEAN=0 DEFAULT=0` on `436cafd19` and `5d655bfef`.

**Index row:** | F-6 | 2026-11-15 | med | process-gap | mitigated | **A second gate-only test missed by six green task reviews** — `result_caps` wants a `cap-class` line on `KEY_HOT_CAP`; per-task reviews run no suite (see F-4) |

## Closed

Swept 2026-12-17 (D16). cap-class: NOT_A_CAP exists (src/librarian/lifecycle/schema.rs:484, commit 356803a85). The process gap is held by the open friction 2026-12-15-a-new-cap-constant-fails-the-gate-only-result-caps-needs-a.
