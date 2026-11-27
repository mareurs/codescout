---
kind: entry
status: fixed
title: Box migrate dry-run test expects the old no-mapping notice
anchors:
- tests/cli_box.rs#migrate_dry_run_writes_nothing_and_lists_every_move sha256:4f6133ad58600f2971ba56d0ade21f6622ed21bc041eb88c5c12c7c97bb929a9
closed: 2026-11-27
created: 2026-11-27
entry_kind: bug
log:
- '2026-11-27 open created codescout:anonymous'
- '2026-11-27 open -> landed codescout:anonymous'
- '2026-11-27 landed -> fixed codescout:anonymous'
status_since: 2026-11-27
---

**Summary:** The box migration dry-run integration test expects the mapping notice without the new grouping recipe.

**Symptom:** `migrate_dry_run_writes_nothing_and_lists_every_move` reports `missing "mapping: none (every collection becomes a box of one)"`, though the CLI emits that notice followed by the `--mapping` example.

**Reproduction:** On `f9464ef5f94ed6bc8aad017e9779a3f168b17f7d`, run `scripts/with-slot.sh cargo nextest run --no-default-features --test cli_box -E 'test(=migrate_dry_run_writes_nothing_and_lists_every_move)'`.

**Root cause:** `e44645222` extended the no-mapping line for plans with multiple collections. `tests/cli_box.rs#migrate_dry_run_writes_nothing_and_lists_every_move` still compares the whole line with the earlier wording.

**Evidence:** The integration gate failed the test in both Rust profiles. The same expected-versus-actual mismatch appeared in an isolated run without the box search patch.

**Fix:** Update the exact expected line to include the grouping example. Keep the existing assertions about planned moves and the absence of writes.

**Tests added:** The existing migration integration test covers the correction.

**Resume:** Record fix provenance after the integration gate passes.

## Fix provenance

- **SHA:** `7a011af61811ddda578a4ede421bdd2aebe8a0d0` (`experiments`)
- **patch-id:** `662035c4a1459a506fed1d0d73c1cfb97e36b560`

## Closed

The dry-run test now accepts the grouping hint on the mapping line. The fix already on experiments passed in both Rust configurations of the integration gate.
