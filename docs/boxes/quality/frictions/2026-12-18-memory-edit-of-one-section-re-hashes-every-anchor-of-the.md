---
kind: entry
status: fixing
title: memory edit of one section re-hashes every anchor of the topic, so a one-line text fix marks the topic as reviewed against code files nobody read
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:c60ceba3-b84a-4c09-910e-e4586f9cb0ae'
- '2026-12-20 inbox -> fixing codescout:agy:e5956d9d-04cb-4468-ab12-6c7c5ea3b5a2'
session: c60ceba3-b84a-4c09-910e-e4586f9cb0ae
severity: low
status_since: 2026-12-20
tool: memory
---

No detail given.

## Now

Fixed on `experiments` in commit `d70e37618`: `SectionChange::touched_text` scopes `update_anchors_on_section_write` so `memory edit` only re-hashes anchors cited in `old_string`/`new_string` (and `memory add` only those in the appended text), leaving untouched anchors stale until explicitly reviewed. Verified on `3edcb9ad3`: `cargo test --lib` (782 passed, 0 failed), `cargo test --test cli_box -- core_promote` (4 passed, 0 failed), `cargo clippy --lib --bins --tests -- -D warnings` (0 warnings). Release binary rebuilt at 2026-12-20 21:05; pending `scripts/friction-probe.py` re-measurement for `fixed-verified`.
