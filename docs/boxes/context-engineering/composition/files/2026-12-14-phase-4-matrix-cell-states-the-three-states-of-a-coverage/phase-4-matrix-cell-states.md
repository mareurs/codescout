Build a coverage matrix with three states per cell:

- **✓** — content present, longer than the empty stub.
- **EMPTY** — content byte-equal to the canonical empty stub from
  memory-templates.md. Counts as ✓ for `domain-glossary` and `gotchas`
  only. For other topics, treat EMPTY as MISSING.
- **MISSING** — read returns "not found" / null / error / content shorter
  than the stub.

