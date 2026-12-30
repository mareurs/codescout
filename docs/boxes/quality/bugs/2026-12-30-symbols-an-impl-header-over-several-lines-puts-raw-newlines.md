---
kind: entry
status: open
title: 'symbols: an impl header over several lines puts raw newlines into the methods line'
created: 2026-12-30
entry_kind: bug
log:
- '2026-12-30 open created codescout:891cf4ff-63ff-4a84-a63b-ab3c2fe013f2'
severity: low
status_since: 2026-12-30
anchors:
- src/tools/symbol/symbols.rs sha256:d1a84142f634ca06742c7c1791e9b46a8f8a94cca7ab030f2bf6221e00199c90
- src/symbol/query.rs sha256:57d1bfada0e870d01bc4fada4d0af11c3e635d0e75f6edf575087332ebd02179
---

## Summary
For `impl<A, B> Foo<` with its arguments on separate lines, the line `methods in this file: …` and the call that it names hold raw newlines.

## Evidence
A review ran it on 2026-12-30. This repository has no such header, so the effect here is zero; other Rust projects can have one.

## Fix to try
Collapse the whitespace of the owner in `methods_outside_the_body` (src/tools/symbol/symbols.rs), and compare with collapsed whitespace in `symbol_name_matches` (src/symbol/query.rs), or the shortened call finds nothing.

## Done when
A test with a header over several lines shows a line without newlines, and the call that it names returns the method.
