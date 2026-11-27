---
kind: entry
status: fixed
title: The plan mandated a test pattern the crate bans
closed: 2026-09-14
created: 2026-08-11
entry_kind: finding
status_since: 2026-08-11
archived: 2026-11-28
---

## F-3 — The plan mandated a test pattern the crate bans

**Observed:** Task 6, by the implementer.

**Got:** the plan's Global Constraints said env-mutating tests use `EnvGuard` + `#[serial]`. `docs/conventions/test-env-isolation.md` bans that pattern crate-wide (post-`d4ab34c71d668020`) and names the alternative. The plan repeated the instruction in three places.

**Probable cause:** written from memory of the convention rather than from the convention. Memory `conventions` still carried the older form.

**Fix:** resolve env once at the edge into a struct, pass it inward, test the merge as a pure function. Corrected in the plan at `893ade0e`.

**Severity:** high — it would have propagated to every remaining task.

**Status:** fixed-verified.

**Index row:** | F-3 | 2026-08-11 | high | plan-prose | fixed-verified | The plan mandated a test pattern the crate bans, in three places |
