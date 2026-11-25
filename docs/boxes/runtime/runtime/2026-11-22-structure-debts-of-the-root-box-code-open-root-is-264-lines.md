---
kind: entry
status: done
title: 'Structure debts of the root box code: open_root is 264 lines and read, root and check import each other in a ring'
closed: 2026-11-23
created: 2026-11-22
entry_kind: residual
log:
- '2026-11-22 open created codescout:a9feb838-baf7-46d9-b01c-80a39ee1f6d5'
- '2026-11-23 open -> done codescout:a9feb838-baf7-46d9-b01c-80a39ee1f6d5'
status_since: 2026-11-23
topics:
- default-box
---

Measured on 2026-11-22 at the merge: `open_root` in src/cli/boxes/open.rs is 264 lines (text and JSON views in one function). The imports form a cycle: `read.rs` uses `root` (`declares_topics`, `topic_counts`), `root.rs` uses `check` (`Addendum`), `check.rs` uses `read` (`clipped`, `unread_json`). Rust allows it, so it compiles. A change to the topic helpers touches all three files.

**Possible fix:** move `declares_topics` and `topic_counts` into a small module that both `read` and `root` import, and split the text view of `open_root` from its JSON view. No behavior change. Do it when the next change to the root view touches these files anyway.

## Closed

Done in two commits. `991c70681`: the topic rule (`topics_of`, `topics_in`, `normal`, `declares_topics`, `topic_counts` and the field name) moved from `root.rs` into the new module `src/cli/boxes/topics.rs`, which imports no other box module. `read.rs` now imports `topics`, so the ring `read` to `root` to `check` to `read` is gone (checked in the imports: read imports topics, root imports check and topics, check imports read). `0f6296d97`: `open_root` is 14 lines. It calls `gather_root` (37 lines, one `RootFacts` struct), then `root_json` (54) or `root_text` (78, with the helpers `root_head`, `missing_lines` and `root_tail`). Code moved verbatim, with no behavior change. The 604 box tests and 156 CLI integration tests pass. Measured before the change, so the entry does not overstate it: the topic helpers had changed in one commit since 2026-11-15, and the ring had cost no co-change so far. The reason for the split is that the six rebases of the branch conflicted inside `open_root`. The full gate has one red test, `prompts::tests::reader_docs_contain_no_retired_call_forms`, caused by line 146 of `.codescout/memories/artifact-identity-state.md` (commit 812174f45 of a peer session); it is not part of this change.
