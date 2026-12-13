---
kind: entry
status: open
title: The Kotlin extractor drops the members of a class with a primary constructor, and drops a class that holds a companion object
created: 2026-12-13
entry_kind: bug
log:
- '2026-12-13 open created codescout:e9c710d3-2133-418f-9ac9-90446b88c0c1'
severity: med
status_since: 2026-12-13
---

**Seen:** 2026-12-13, probe. `class K(val a: Int) { fun m() {} }` yields K but not K/m or K/a; `class K { fun m() {} }` yields K/m. `class K { companion object { const val C = 1 }\n fun m() {} }` yields no symbol at all, not even K. A longer sample mixing top-level val, object, fun and such a class also lost `fun g` and `object O`; that mix was not reduced further. Anchors at Kotlin members of such classes are refused.

**Fix direction:** read extract_kotlin_symbols against the kotlin_ng node kinds for class_declaration with a primary_constructor and for companion_object.
