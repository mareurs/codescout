---
kind: entry
status: open
title: 'clippy -D warnings is red on experiments: question_mark in rewrite.rs input_of match'
created: 2026-12-29
entry_kind: bug
log:
- '2026-12-29 open created codescout:11524cc6-514a-433f-9da3-1e332885a596'
severity: med
status_since: 2026-12-29
anchors:
- src/cli/boxes/write/rewrite.rs sha256:c2322e4e6722ab4234dd112c96c5f6297e73e7886a366f650386e235fb2d512d
---

**Seen 2026-12-29** at 5090b7c2a merged into a branch, with rust 1.99: `cargo clippy --all-targets -- -D warnings` exits 101 with one error, `this match expression can be replaced with ?`, at `src/cli/boxes/write/rewrite.rs:787` (`match input_of(&src, stdin)`, arm `Err(r) => return Err(r)`). The branch was clean before it took `experiments`.

**Fix:** bind the value with `let obj = input_of(&src, stdin)?;` and drop the match. The gate runs clippy, so the next release stops here.
