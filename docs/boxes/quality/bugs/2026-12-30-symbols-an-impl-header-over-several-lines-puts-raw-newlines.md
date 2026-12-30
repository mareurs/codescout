---
kind: entry
status: fixed
title: 'symbols: an impl header over several lines puts raw newlines into the methods line'
anchors:
- src/tools/symbol/symbols.rs sha256:d1a84142f634ca06742c7c1791e9b46a8f8a94cca7ab030f2bf6221e00199c90
- src/symbol/query.rs sha256:57d1bfada0e870d01bc4fada4d0af11c3e635d0e75f6edf575087332ebd02179
closed: 2026-12-30
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
- '2026-12-30 open -> landed codescout:711c98b2-0f50-43a5-ae33-760b668bb0a0'
- '2026-12-30 landed -> fixed codescout:711c98b2-0f50-43a5-ae33-760b668bb0a0'
severity: low
status_since: 2026-12-30
---

## Summary
For `impl<A, B> Foo<` with its arguments on separate lines, the line `methods in this file: …` and the call that it names hold raw newlines.

## Evidence
A review ran it on 2026-12-30. This repository has no such header, so the effect here is zero; other Rust projects can have one.

## Fix to try
Collapse the whitespace of the owner in `methods_outside_the_body` (src/tools/symbol/symbols.rs), and compare with collapsed whitespace in `symbol_name_matches` (src/symbol/query.rs), or the shortened call finds nothing.

## Done when
A test with a header over several lines shows a line without newlines, and the call that it names returns the method.

## Fix provenance

- **SHA:** `4556249b6b89be1ceb8f907b549291696725b985` (`experiments`)
- **patch-id:** `f5bac9898f46267eba9cd82abc470bff90e4ebe8`

## Closed

Fixed in 4556249b6 (merged at 64c12cde5): collapse_type_whitespace collapses multi-line impl headers and trailing generic commas in methods_outside_the_body (primary call owner and secondary impl labels) and symbol_name_matches resolves the one-line Type/<method> call against both AST and LSP symbol trees.
