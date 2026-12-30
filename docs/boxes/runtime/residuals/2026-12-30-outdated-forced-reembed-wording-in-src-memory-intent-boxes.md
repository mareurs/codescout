---
kind: entry
status: done
title: Outdated forced-reembed wording in src/memory/intent/boxes.rs doc and src/cli/boxes/read.rs fixture hint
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

Identified during `derived-vector-marker-drift` (`30503045e`): because sync now forgets markers whose vectors are missing and re-embeds them automatically on a plain `reindex`, the doc comment on `add_coverage` in `src/memory/intent/boxes.rs` ("needs a forced re-embed") and a test fixture string in `src/cli/boxes/read.rs` (`reembed=true`) still describe the pre-fix text.

**Next step:** Update the `add_coverage` doc comment in `src/memory/intent/boxes.rs` and the fixture string in `src/cli/boxes/read.rs`.

## Closed

Fixed in 3961f2f4f and cff2d7f95 (merged in b6eb48ca7): add_coverage doc and read.rs test fixture describe plain reindex.
