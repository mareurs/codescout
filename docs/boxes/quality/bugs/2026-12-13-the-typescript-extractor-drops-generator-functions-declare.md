---
kind: entry
status: fixed
title: The TypeScript extractor drops generator functions, declare function signatures and the members of declare namespace
closed: 2026-12-13
created: 2026-12-13
entry_kind: bug
log:
- '2026-12-13 open created codescout:e9c710d3-2133-418f-9ac9-90446b88c0c1'
- '2026-12-13 open -> fixed codescout:e9c710d3-2133-418f-9ac9-90446b88c0c1'
severity: low
status_since: 2026-12-13
---

**Seen:** 2026-12-13, probe. `function* gen(){}` and `export function* gen(){}` (generator_function_declaration), `declare function over(a: string): void;` (function_signature) and `function f(): void` inside `export declare namespace DN {}` are not returned by extract_ts_symbols, so an anchor path#gen, path#over or path#DN/f is refused. `export default async function`, abstract and declare classes are returned.

**Fix direction:** add the missing node kinds to extract_ts_symbols.

## Closed

Fixed in aad35f52a: generator_function_declaration is extracted, and a body-less function_signature (declare function, a member of declare namespace) names a symbol when no declaration of that name exists, so an overload set stays one symbol. Tests: ts_generators_and_declared_function_signatures_are_extracted, a_ts_overload_set_stays_one_symbol_whatever_wraps_its_signatures.
