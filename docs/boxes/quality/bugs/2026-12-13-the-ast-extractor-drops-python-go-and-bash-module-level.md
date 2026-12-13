---
kind: entry
status: open
title: The AST extractor drops Python, Go and bash module-level constants, so an anchor cannot name them (same class as the TypeScript data const)
created: 2026-12-13
entry_kind: bug
log:
- '2026-12-13 open created codescout:e9c710d3-2133-418f-9ac9-90446b88c0c1'
severity: med
status_since: 2026-12-13
---

**Seen:** 2026-12-13, probe of extract_symbols_from_source after the fix 95e5c2de9. `SYSTEM = "x"`, `X: str = "y"` and class variables `K/V` (Python), `const X`, `var Y`, grouped `const (...)` (Go) and `X=1` / `readonly Z=3` (bash) are not returned, so `--anchor path#NAME` is refused with symbol not found. Java fields and Rust const/static are returned.

**Fix direction:** extend extract_anchorable_symbols_from_source (the anchor-only pass added in 95e5c2de9) to these languages, not the symbols listing.
