---
kind: entry
status: fixed
title: Symbols overview reports a declaration-only startup response as zero uses
anchors:
- src/tools/symbol/overview_uses.rs#count_uses sha256:bad71093239167a8077465a6fd30c8e1e8666910747b08a337e4872ec6b29eaf
closed: 2026-12-17
created: 2026-12-15
entry_kind: bug
log:
- '2026-12-15 open created codescout:anonymous'
- '2026-12-15 open -> landed codescout:anonymous'
- '2026-12-17 landed -> fixed codescout:966ccd7c-c443-48a4-8f56-f284200a07d6'
severity: low
status_since: 2026-12-17
---

## Summary

The single-file overview can show `uses=0` for a symbol while the language server is building its reference index. In the live repro, the overview of `consumer/src/radar/boxes.ts` showed zero for `readOpenWork`. The dedicated `references` call returned seven locations including the declaration, and a later overview showed six uses. The live repro did not capture the first raw LSP payload.

## Reproduction and cause

On `01431d1cb`, `a_declaration_only_answer_while_starting_is_provisional` fails with `Count(0)`. It supplies only the declaration from a mock in its cold-start window. The overview subtracts the declaration and accepts the zero immediately.

## Fix and verification

An overview that starts inside the existing LSP startup window treats a declaration-only answer as `uses=?` and offers the single-symbol `references` check. The mock integration test uses the same reply with and without the startup window and verifies both the rendered count and the note. All 57 targeted overview and references-settling tests passed. Integration verification is pending.

Source friction: `quality/frictions/2026-12-14-symbols-overview-uses-0-for-readopenwork-src-radar-boxes-ts`.

## Fix provenance

- **SHA:** `0f6a5d48efb360fb8f25d9dbaec4486eeecdc377` (`fix/symbols-startup-use-count`)
- **patch-id:** `533936d3452fd09e54f13d29d77e670a0dad1eaf`

## Closed

Verified 2026-12-17 on HEAD 0fb7ddf6d: patch of 0f6a5d48e is in HEAD; tools::symbol::overview_uses_tests::a_declaration_only_answer_while_starting_is_provisional passes in a full nextest --lib run (13210 passed). The pending integration verification is discharged.
