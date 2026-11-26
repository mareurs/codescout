---
kind: entry
status: fixed
title: A failed output-buffer lookup blocks native Codex formatting across profiles
anchors:
- src/tools/provenance_fence_context.rs#scope_root sha256:ca98980b1641909a8b68eb3a1144dcdb7f17f9c271ae1644920f0f66db78d04c
closed: 2026-11-26
created: 2026-11-26
entry_kind: bug
log:
- '2026-11-26 open created codescout:anonymous'
- '2026-11-26 open -> landed codescout:anonymous'
- '2026-11-26 landed -> fixed codescout:anonymous'
severity: medium
status_since: 2026-11-26
---

## Summary

A `run_command` request that stops on a missing output handle writes the same durable coordinator marker as an actual shell command. The opt-in Codex formatter then refuses work in the same profile and in other profiles sharing that coordinator.

## Symptom

`run_command` returns `buffer reference not found: @cmd_ffffffff`. A later verified formatter call returns `UNKNOWN: uncertified shell descendants remain possible in this coordination domain`. A fresh Codex profile and a separate checkout that use the same isolated coordinator get the same refusal.

## Reproduction

Tested with experimental Codex `codex:019180abbbf15aef36a7c2f0293bf1f9f228c3e9` and Codescout `483e0d22b`, using a disposable profile, checkout and coordinator mount. The relevant source files were unchanged at the investigation HEAD `494b97814`.

1. In `functions.exec`, call Codescout `run_command` with `{"command":"tail -1 @cmd_ffffffff","effect":"read"}`. Confirm the missing-buffer result.
2. Edit a tracked Rust file through MCP. Run `./bundled/fmt-mine.sh` with native proof enabled.
3. Start a fresh profile in a separate checkout using the same coordinator. Repeat the edit and formatter without any prior `run_command`.

## Root cause

`src/tools/provenance_fence_context.rs#scope_root` calls `mark_unverified_shell` before polling any ordinary `run_command` future. `src/tools/run_command/mod.rs` resolves buffer references before calling `run_command_inner`, and the missing buffer returns from that resolver. The Codex producer checks the shared marker before it admits the next formatter.

## Evidence

An extra replay returned the missing-buffer error and ended after the MCP edit. It did not call the formatter. The previously empty coordinator contained `.codescout/unverified-shell-v1` after that replay. The multi-profile run also refused formatting in a fresh profile and a different checkout. Both fixtures retained the unformatted edit exactly.

A clean control formatted the fixture, including after `workspace(activate)` and `symbols`. An actual shell control ran `printf discovery-control` with `effect:"read"` and also caused a formatter refusal. Its outcome is expected because the caller's effect field does not certify subprocess behavior.

## Fix

Pending. Distinguish a verified early return before shell startup from evidence of an arbitrary process. The durable marker must still be written before any unverified process can start, with startup denied if marker persistence fails. Record bounded no-spawn evidence in trusted result metadata for the early return so the historical checkpoint validator can retain wrapper coverage. The proof cannot be inferred from the declared effect, command string, or error text. Do not clear existing coordinator markers as part of this change.

## Tests added

None. Live counterfactuals used disposable checkouts and profiles, including the no-formatter replay that isolated the marker creation.

## Resume

Cover a missing buffer in the same profile and in a second profile using the same coordinator, with a genuine shell launch as a refusal control. Verify the formatter edits the Rust file after the early error and preserves it when shell effects remain unknown.

## Fix provenance

- **SHA:** `11715c0a7491382783b839d3e35ded4df7473c6b` (`experiments`)
- **patch-id:** `f3111ff4369376af38488fa8c2d3f00f04440876`

## Closed

The MCP server now marks uncertainty before an unverified child can start and returns typed result metadata when a completed run_command never reached a child spawn. Native history uses the journaled metadata to preserve formatter proof. The server still marks before Git telemetry that can run a configured hook. Existing uncertainty markers remain in place.

Verified with the Rust wire regression and the native history suite. A live replay with the experimental Codex producer reproduced the original missing-buffer response, then formatted the file; a fresh profile sharing the same coordination directory formatted too. A control that actually ran a shell kept the uncertainty marker, refused formatting, and preserved the unformatted bytes.
