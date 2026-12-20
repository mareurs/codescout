---
kind: entry
status: open
title: 'root::refusal: the variable searches_every_box also covers list/show/check of one collection; it means ''does not read the root ledger'', rename it'
created: 2026-12-20
entry_kind: residual
log:
- '2026-12-20 open created codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
status_since: 2026-12-20
---

**What is left:** in `src/cli/boxes/root.rs`, `refusal()`, the boolean `searches_every_box` decides that a moved call may run with no root ledger. It holds for `find` and `list` with a filter (which search every box), and also for `list <collection>`, `show <collection> <entry>` and, since 64d2d39b2 (merged as 3df596ffb), `check <collection>`, which read one collection. What they share is that none reads the root ledger.

**Next step:** rename it to `reads_no_root_ledger` (or similar) and update the comment above it; behaviour does not change, so the existing tests of `refusal` and `cli::boxes::` are the check.

**Why not done:** out of scope for the `box check` friction fix; a rename in a shared file is its own change.
