---
kind: entry
status: wontfix
title: Decide whether grep(path="src/*.rs") should split a glob-shaped path into path + glob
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

After `51baecbc6` (`grep-missing-path-and-symbols-timeout`), passing a missing glob-shaped `path` like `grep(path="src/*.rs", ...)` is refused with a hint telling the caller to pass the glob in `glob`.

**Next step:** Decide (per Iron Law F / leniency ADR) whether `grep` should automatically split an unambiguous glob-shaped `path` (`src/*.rs` -> `path="src"`, `glob="*.rs"`) with an `understood` / correction note, or keep the explicit refusal + hint.

## Closed

Measured 2026-12-30 over 30 days of usage.db: only 1 of 13,556 grep calls passed a glob in `path`, so the explicit refusal + hint pointing to `glob` (`51baecbc6`) is sufficient without adding implicit path splitting.
