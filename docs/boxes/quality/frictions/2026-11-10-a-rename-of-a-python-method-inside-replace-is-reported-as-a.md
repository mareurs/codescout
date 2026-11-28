---
kind: entry
status: fixed-verified
title: A rename of a Python method inside `replace` is reported as a dropped definition
closed: 2026-11-28
created: 2026-11-10
entry_kind: friction
fr: FR-13
friction_kind: misleading-output
log:
- '2026-11-28 open -> fixed-verified codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
severity: med
status_since: 2026-11-28
tool: edit_code
---

## FR-13 — A rename of a Python method inside `replace` is reported as a dropped definition

**Valid:** dated 2026-11-10

**Kind:** misleading-output · **Tool:** `edit_code` (replace) · **Severity:** med

**Status:** open

**Fix:** committed in `ba299e6bf` (patch-id `70afc992b3b2d4dc4c3bd177475fae5060fcf7f5`), 2026-11-11. The real shape was a body that declares several symbols, not a rename: the refusal now says so and routes the extras to `insert`. The ledger's Python `pre_set` hypothesis did not reproduce. Checked live on a rebuilt server (2026-11-12, binary built 13:49 EET), in a scratch Rust crate: `edit_code(replace, symbol=replace_me, body=<fn alpha + fn beta>)` was refused with `a body that declares 2 symbols (\`alpha\`, \`beta\`) and none of them is \`replace_me\`` and a hint naming `replace` then `insert`, or `rename`; the file's SHA-256 was identical before and after. Rust only: the original rows were Python methods, and no Python crate was run. A body that keeps the target's name and adds one more (`replace_me` + `extra_one`) is not refused: it is written and answered with `also_defined: ["extra_one"]`. Status stays open until `usage.db` shows the effect.

A rename hidden inside a `replace` body on a Python method is reported as "dropped the symbol definition", not as a rename. Two rows are confirmed (223327 on 2026-10-28 and 232089 on 2026-10-29), inside a family of 30 `replace_dropped_sibling` rows (12 sessions). In row 223327 the body declares `def test_errored_run_with_no_model_work_is_invalid` for the symbol `IntegrityTest/test_errored_run_is_invalid`, which is a pure rename. The same cause on Rust gets the right message ("`replace` cannot rename", row 248940). Of 3 sampled rows, 0 recovered with a `replace` on the same symbol: 2 went to remove plus insert and 1 to `edit_file`. The archived bug of 2026-09-13 fixed the rename message, and this Python shape still falls through. The mechanism is a hypothesis, not reproduced.

**Detail:** [replace-rename-of-a-python-method-is-reported-as-a-dropped-definition.md](../../../trackers/frictions/replace-rename-of-a-python-method-is-reported-as-a-dropped-definition.md)

**Index row:** | FR-13 | 2026-11-11 | med | misleading-output | edit_code | open | **A rename of a Python method inside `replace` is reported as a dropped definition** — 2 rows confirmed of 30 |

## Closed

Fixed in ba299e6bf (patch-id 70afc992b3b2d4dc4c3bd177475fae5060fcf7f5): corruption_verdict in src/symbol/edit.rs now returns TargetReplacedBySeveral and the refusal names the symbols and routes them to insert/rename. Python regression test at src/tools/symbol/tests.rs:8028; usage.db shows 0 replace_dropped_sibling rows on .py inputs after the fix.
