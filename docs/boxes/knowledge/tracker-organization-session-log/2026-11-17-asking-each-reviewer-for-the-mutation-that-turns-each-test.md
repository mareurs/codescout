---
kind: entry
status: done
title: Asking each reviewer for the mutation that turns each test red found five defects that green suites hid
closed: 2026-11-17
created: 2026-11-17
entry_kind: win
status_since: 2026-11-17
archived: 2026-12-01
---

## W-8 — Asking each reviewer for the mutation that turns each test red found five defects that green suites hid

**Valid:** dated 2026-11-17

**Pattern:** every task of the entry-log plan got a fresh Opus reviewer (reconnaissance loaded; the testing skill for the tasks that were mostly tests), and each reviewer was asked to name, per test, the production mutation that turns it red. The controller verified each Important claim at the bytes before ruling.

**Found (all fixed before the merge):** the item grammar was not injective (a transition to a status named `confirmed` read back as another event); a null `log:` silently got no item; the production status path (`update_entry`) had no log assertion; the test for "`log` in extra is refused" stayed green when `log` was not reserved (undeclared also refused it), so the null-wipe path had no test; and the final review found two tools (`event_create`, `link`) that wrote an entry's status outside the lifecycle path, which made the spec's premise false.

**Counterfactual:** with green suites as the only signal, all five would have merged: each suite was green before the review. The mutation question is what exposed them. One suggestion of mine (remove `log` from `RESERVED` as the mutation) was itself wrong: it reddened 14 tests for the wrong reason, and the implementer found the right mutation.

**Rests on:** the plan `docs/superpowers/plans/2026-11-17-entry-log.md` and the commits `9462b54e1` to `7c5ff722b` on `experiments`.

**Index row:** | W-8 | 2026-11-17 | high | a per-task Opus review that must name, for each test, the production mutation that turns it red, plus the controller checking each Important claim at the bytes | five defects (non-injective grammar, null log ignored, an unpinned production path, a test that did not pin what it claimed, two tools that bypassed the write path) would have merged behind green suites | validated |
