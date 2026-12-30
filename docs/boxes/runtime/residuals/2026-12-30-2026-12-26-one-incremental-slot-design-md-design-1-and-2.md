---
kind: entry
status: done
title: '2026-12-26-one-incremental-slot-design.md Design 1 and 2 predate the 40-96 GiB mid-RAM pool tier'
claimed_by: 9bb52739
closed: 2026-12-30
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-30
---

Identified during `cargo-1-101-slot-eviction` (`c3c3f4829`, `c7b4b16d8`): Design points 1 and 2 of `docs/superpowers/specs/2026-12-26-one-incremental-slot-design.md` do not yet describe the 40 to 96 GiB machine tier landed in `b8b6318d5` (`2615bb588`), so the `lease_gate_target` anchor hash was intentionally left marked as changed until the prose is amended.

**Next step:** Amend Design 1 and 2 of `docs/superpowers/specs/2026-12-26-one-incremental-slot-design.md` for the 40-96 GiB machine tier and re-anchor `lease_gate_target`.

## Closed

Fixed in 93fb31202 (merged in b6eb48ca7): Design 1 and 2 describe the 40-96 GiB 8-tree pool tier and lease_gate_target anchor is fresh.
