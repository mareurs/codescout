---
kind: entry
status: fixed
title: 'EngineDecl.writes_at is enforced by nothing: a moved ledger write leaves it stale and no test fails'
closed: 2026-12-17
created: 2026-12-17
entry_kind: bug
log:
- '2026-12-17 open created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-17 open -> fixed codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
severity: low
status_since: 2026-12-17
---

## Observed

`src/engines/mod.rs:158-162` documents that nothing enforces `EngineDecl::writes_at`. The only read is `assert!(e.writes_at.is_empty())` at `src/engines/mod.rs:512`, which covers the one row that cannot be stale (`craft-skills`, an empty list). Verified 2026-12-17 by grep: the other rows (`engines::emitters`, `tools::core::guide_emit`, `tools::guide`) are only written, never read.

## Failure scenario

A change moves a `ledger.insert` call to another module. Compiler and tests stay green. `writes_at` keeps naming the old module, and the next reader trusts it. This already happened once: the opener and rule rows named `tools::core::types` until Plan 3 moved both writes into `engines::emitters`, and the stale rows survived two review rounds.

## Fix direction

Either a test that checks each `writes_at` module path exists in `src/` and contains a ledger write, or delete the field and keep the one-line prose table. Pick one: a second copy that nothing checks is the cost.

## Source

Friction F-49 of knowledge-log/prompt-surface-measurement-session-log (2026-09-02). Verified still live by the D16 sweep of 2026-12-17.

## Closed

Fixed by 6cb45681e (experiments): the field writes_at is deleted. emit_post, a function pointer the compiler checks, is the engine's writer, and the prose table of write sites in src/engines/mod.rs stays as the one list. New test every_ledger_participant_names_its_post_phase_writer requires an emit_post for each ledger participant. Gate green on the rebased tip (14528 Rust tests, 3465 Python).

## Fix provenance

- **SHA:** `6cb45681eb1143611ed8d6fed657064db42f91ce` (`experiments`)
- **patch-id:** `f9cb95c4eedb71a94b884f5197d3a8626394d8ec`
