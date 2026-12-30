---
kind: entry
status: wontfix
title: resolve_read_path_for reports 'path not found' for a path below an unreadable directory
closed: 2026-12-30
created: 2026-12-30
direction: code-mode
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 open -> wontfix codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
source: grep-missing-path-and-symbols-timeout
status_since: 2026-12-30
---

While `grep` (`51baecbc6`) distinguishes `NotFound` from `PermissionDenied` via `is_missing`, `resolve_read_path_for` (`src/fs/mod.rs`) and `src/tools/tree.rs` still classify a path below an unreadable directory as `"path not found"`.

**Next step:** Move `is_missing` to `src/fs/mod.rs` and reuse it in `resolve_read_path_for` and `src/tools/tree.rs` so permission errors are reported accurately across `symbols`, `tree`, and `read_file`.

## Closed

Measured 2026-12-30 over usage.db: 0 of 30 recorded path-not-found refusals in symbols and tree involved a permission-denied ancestor directory.
