---
kind: entry
status: open
title: 'Structure debts of the root box code: open_root is 264 lines and read, root and check import each other in a ring'
created: 2026-11-22
entry_kind: residual
log:
- '2026-11-22 open created codescout:a9feb838-baf7-46d9-b01c-80a39ee1f6d5'
status_since: 2026-11-22
topics:
- default-box
---

Measured on 2026-11-22 at the merge: `open_root` in src/cli/boxes/open.rs is 264 lines (text and JSON views in one function). The imports form a cycle: `read.rs` uses `root` (`declares_topics`, `topic_counts`), `root.rs` uses `check` (`Addendum`), `check.rs` uses `read` (`clipped`, `unread_json`). Rust allows it, so it compiles. A change to the topic helpers touches all three files.

**Possible fix:** move `declares_topics` and `topic_counts` into a small module that both `read` and `root` import, and split the text view of `open_root` from its JSON view. No behavior change. Do it when the next change to the root view touches these files anyway.
