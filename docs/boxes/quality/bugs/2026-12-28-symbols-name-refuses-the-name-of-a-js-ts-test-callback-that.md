---
kind: entry
status: open
title: symbols(name=…) refuses the name of a JS/TS test callback that it prints itself, as "looks like a regex"
tags:
- symbols
- typescript
created: 2026-12-28
entry_kind: bug
log:
- '2026-12-28 open created codescout:24a8005d-a346-457a-8ebf-225b8e3f05c0'
severity: low
status_since: 2026-12-28
---

**Reproduced 2026-12-28** on the installed binary, in a TypeScript repository: `symbols(path=<file>)` lists `test("adds") callback`. `symbols(name='test("adds") callback', path=…)` is refused: "pattern looks like a regex (found regex syntax) — symbols searches symbol names, not text", with the hint "Use grep(pattern=…)".

**Cause, read in the code:** `is_regex_like` (`src/tools/core/guards.rs`) takes any `(` followed by `)` as a regex group. The TypeScript server names every function passed to a call `<callee>(<strings>) callback`, so each of these names matches. `Symbols::call` (`src/tools/symbol/symbols.rs`) skips the check only in exact name-path mode.

**Ways that work, both run:** the same name with `exact=true`, and a part of the test's own text without the parentheses (`name="change names a flip"`). The refusal names neither, and its hint leads away from the tool.

**Smallest fix, not built:** let a name that ends in ` callback` through the check, or search it as an exact name. A test title may also hold `.*`, `|` or `[a-z]`, so a change of the parenthesis rule alone is not enough.
