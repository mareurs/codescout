---
kind: entry
status: fixing
title: box supersede of a decision in another box prints a git line that names only the new entry, not the old entry it closed
created: 2026-12-20
entry_kind: friction
friction_kind: other
log:
- '2026-12-20 inbox created codescout:1c3ea741-8189-4fcc-a66e-2d73829848bf'
- '2026-12-20 inbox -> fixing codescout:agy:e5956d9d-04cb-4468-ab12-6c7c5ea3b5a2'
session: 1c3ea741-8189-4fcc-a66e-2d73829848bf
severity: low
status_since: 2026-12-20
tool: box
---

## Evidence (auto)

- row 440791 · call:box horizon/supersede · - · 2026-12-20 18:39:35.802 · exit code 2: `source` is not a key of a supersession; the keys are: title, body, fields (the kind is `decision`, and `--anchor` gives the anchors)

## Now

Fixed on branch `fix/triage-wave-c` in commits `7ebd9b622` and `598d79332` (landing on `experiments`): when `supersede_through` writes a decision into a non-batched box and closes an old entry in a `commit: batched` box, it keeps batching the closed file and prints `recorded for \`codescout box flush\`: <paths>` alongside the git commit line (and sets `recorded` in `--json`), matching `refused_after_writes`. Verified on `598d79332`: `cargo test --lib` (`cli::boxes::write::tests::supersede`, `a_supersede_records`, `librarian::tracker_migration`, `cli::trackers`: 235 passed, 0 failed), `cargo clippy --lib --bins --tests -- -D warnings` (0 warnings). Pending rebuild and `scripts/friction-probe.py` re-measurement for `fixed-verified`.
