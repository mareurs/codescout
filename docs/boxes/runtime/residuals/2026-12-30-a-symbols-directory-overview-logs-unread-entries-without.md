---
kind: entry
status: open
title: A symbols directory overview logs unread entries without rendering a warning in the reply
claimed_by: 9bb52739
created: 2026-12-30
entry_kind: residual
log:
- '2026-12-30 open created codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
- '2026-12-30 edited:claimed_by codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-30
---

Identified during `symbols-glob-and-overview-async-walks` (`6b2e025e8`): directory overviews (`list_overview.rs`) log unreadable walk entries with `tracing::warn!` rather than carrying an unread count into `format_overview_symbols` (`src/tools/symbol/display.rs`).

**Next step:** Decide whether directory overviews should carry the unread count into the reply and render a completeness note in `src/tools/symbol/display.rs`.
