---
kind: entry
status: fixed
title: The Kotlin extractor drops the members of a class with a primary constructor, and drops a class that holds a companion object
closed: 2026-12-13
created: 2026-12-13
entry_kind: bug
log:
- '2026-12-13 open created codescout:e9c710d3-2133-418f-9ac9-90446b88c0c1'
- '2026-12-13 open -> fixed codescout:e9c710d3-2133-418f-9ac9-90446b88c0c1'
severity: med
status_since: 2026-12-13
---

**Seen:** 2026-12-13, probe. `class K(val a: Int) { fun m() {} }` yields K but not K/m or K/a; `class K { fun m() {} }` yields K/m. `class K { companion object { const val C = 1 }\n fun m() {} }` yields no symbol at all, not even K. A longer sample mixing top-level val, object, fun and such a class also lost `fun g` and `object O`; that mix was not reduced further. Anchors at Kotlin members of such classes are refused.

**Fix direction:** read extract_kotlin_symbols against the kotlin_ng node kinds for class_declaration with a primary_constructor and for companion_object.

**Update 2026-12-13:** the primary-constructor half is fixed in fb2014c8d. tree-sitter-kotlin-ng 1.1.0 parses that body as an `enum_class_body` holding an `ERROR` node; the extractor now reads an `ERROR` child as more members.

**Still open:** a `companion object` inside a class makes the grammar return the whole file as one `ERROR` (`(source_file (ERROR (identifier) (function_declaration ...)))`), with no `class_declaration` node, so no extractor change can recover `K`. The fix lies in the grammar (a newer tree-sitter-kotlin-ng) or in a text-level recovery.

## Closed

Fixed in fb2014c8d (primary-constructor members, read from the ERROR node) and 94de1fe3f (a class with a companion object: the text is rewritten before parsing, same byte length and line ends; an unnamed companion becomes `object Companion`). Tests: kotlin_members_of_a_class_with_a_primary_constructor_are_extracted, a_kotlin_companion_object_does_not_lose_its_class.
