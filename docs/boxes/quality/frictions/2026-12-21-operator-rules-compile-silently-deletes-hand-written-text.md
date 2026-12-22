---
kind: entry
status: fixed-verified
title: operator-rules compile silently deletes hand-written text that sits between the BEGIN and END markers
closed: 2026-12-22
created: 2026-12-21
entry_kind: friction
friction_kind: other
log:
- '2026-12-21 inbox created codescout:cde960ca-bd8c-487f-abf5-09e1a4cfa8c4'
- '2026-12-22 inbox -> fixed-verified codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
session: cde960ca-bd8c-487f-abf5-09e1a4cfa8c4
severity: low
status_since: 2026-12-22
tool: operator-rules
---

2026-12-21: `codescout operator-rules compile` replaced everything between the BEGIN and END operator-rules markers in the four profile CLAUDE.md files. A hand-written "Decision Conflicts" section sat inside that block (no ledger row), so compile deleted it with no warning. `check` before the run reported only "missing OP-6", never the foreign text. Recovered from a copy taken before the run and re-inserted above the BEGIN marker; `check` is green.

Fix candidates: `check` reports text inside the markers that no ledger rule generates; or `compile` refuses, or keeps a `.bak`, when it would drop such text.

## Closed

Fixed in `e8299856c` (`patch-id` `bea5e05e7cc218b51b6abd70e540b3c73ec8b858`): `operator_rules::check` now flags unrecognized lines inside the `BEGIN`/`END` generated block even when the rule set or rendered bytes also differ; `operator_rules::compile` delegates to `compile_force(ledger, profiles, false)` with a pre-pass that refuses before writing any profile if unrecognized content sits inside the markers (lines from all ledger rules count as recognized); `codescout operator-rules compile --force` overrides (`check --force` is refused). Verified by `cargo test --lib -- operator_rules:: cli::boxes::natural::tests::` (86/86 passed: 72 `operator_rules::` incl. 4 new tests), `cargo clippy --lib --bins --tests -- -D warnings` (0 warnings), and live replay on rebuilt `target/release/codescout` (Dec 22 08:38, fake HOME with 4 profiles): `check` exited 1 naming the hand-written line, `compile` exited 1 with `profiles already written before this error: none` leaving all 4 profiles untouched, `check --force` exited 1, `compile --force` exited 0 overwriting only the dirty profile, and final `check` exited 0.
