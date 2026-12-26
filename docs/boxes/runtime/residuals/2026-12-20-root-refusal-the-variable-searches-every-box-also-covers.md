---
kind: entry
status: done
title: 'root::refusal: the variable searches_every_box also covers list/show/check of one collection; it means ''does not read the root ledger'', rename it'
closed: 2026-12-26
created: 2026-12-20
entry_kind: residual
log:
- '2026-12-20 open created codescout:b979af4a-f3a8-4f06-8bc8-df209a3f70e3'
- '2026-12-26 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-26
---

**What is left:** in `src/cli/boxes/root.rs`, `refusal()`, the boolean `searches_every_box` decides that a moved call may run with no root ledger. It holds for `find` and `list` with a filter (which search every box), and also for `list <collection>`, `show <collection> <entry>` and, since 64d2d39b2 (merged as 3df596ffb), `check <collection>`, which read one collection. What they share is that none reads the root ledger.

**Next step:** rename it to `reads_no_root_ledger` (or similar) and update the comment above it; behaviour does not change, so the existing tests of `refusal` and `cli::boxes::` are the check.

**Why not done:** out of scope for the `box check` friction fix; a rename in a shared file is its own change.

**Done (2026-12-26, `5c30653ab`..`772312e1f`, merged `67b8b0346`, Claude Opus approved):** renamed `searches_every_box` to `needs_no_root_ledger` in `src/cli/boxes/root.rs` (a live root ledger is still read by cross-box sweeps; these calls simply do not require it to exist), separated `list --ready` from filtered `list` in the inline comment, and updated the `refusal` doc comment to cover all exempt forms. Verified: 31/31 `cli::boxes::root` tests, `clippy --lib -- -D warnings`, `rustfmt --check`.
