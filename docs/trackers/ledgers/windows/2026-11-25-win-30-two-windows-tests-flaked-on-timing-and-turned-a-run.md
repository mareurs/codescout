---
kind: entry
status: mitigated
title: 'WIN-30: two Windows tests flaked on timing and turned a run red'
closed: 2026-11-25
created: 2026-11-25
entry_kind: bug
log:
- '2026-11-25 mitigated created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
no_fix_commit: migrated from windows-platform-support; the fix is the ref and the summary of this entry
status_since: 2026-11-25
---

**Old id:** WIN-30
**Area:** ci
**Since:** 2026-08-07
**Ref:** docs/issues/2026-08-07-windows-ci-timing-flakes-block-the-gate.md
**Old status:** mitigated
**Summary:** Two Windows tests flake on timing/race assumptions and turned a 15-job run red with no code defect. `cold_start_over_budget_returns_none_but_keeps_warming` **fixed** — moved onto tokio's virtual clock (`start_paused` + `tokio::time::Instant`); `0.00s`, deterministic at 25/25, ceiling assertion now exact rather than a 100 ms tolerance. `background_command_with_quotes_captures_output` **mitigated** — its poll no longer discards the `Err` arm and the bound went 5 s → 15 s, so the next MSVC red names its own cause; the intermittency itself was never reproduced. The wine `--skip` is now *explained* rather than pending investigation: wine has no Python launcher. Technically fires WIN-29's reopen trigger; deliberately not reopened — see History.

`ci` · **mitigated** · 2026-08-07 · `docs/issues/archive/2026-08-07-windows-ci-timing-flakes-block-the-gate.md`
`cold_start_over_budget_returns_none_but_keeps_warming` is fixed onto tokio's virtual clock (deterministic 25/25); `background_command_with_quotes_captures_output` is only mitigated — its poll no longer swallows the `Err` arm and the bound went 5s to 15s, but the intermittency was never reproduced.
