---
kind: entry
status: done
title: 'box-list-ranks design: list sorts by created, the hot view by status_since'
closed: 2026-12-24
created: 2026-11-25
entry_kind: friction
log:
- '2026-11-25 open created codescout:f28fefc6-99c0-4659-8dd2-25250cd05f33'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The design says `list` orders live entries "newest `status_since` first" today. `table::rows` (`src/librarian/lifecycle/table.rs:81`) sorts by `created` descending, then key; the hot view sorts by `status_since` descending (`hot_view.rs`, `fn hot_view`). The two orders already differ.

**What I did:** The design's "one order for list and hot view" stays; the constraint "a readme without the new keys ranks as today" must name both current orders, so the builder keeps `list` on `created` when no `rank` is declared, or the operator accepts that `list` moves to the hot view order.

**Worth keeping:** "As today" in a design names the actual sort key read from the code, not the one a test name suggests.

## Closed

The work it describes has ended. Wording fix for one design. (src/librarian/lifecycle/ranking.rs (design 2026-11-26-box-list-ranks landed))
