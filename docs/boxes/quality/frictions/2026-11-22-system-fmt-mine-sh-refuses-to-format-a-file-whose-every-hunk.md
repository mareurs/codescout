---
kind: entry
status: inbox
title: 'system: fmt-mine.sh refuses to format a file whose every hunk is mine, because other sessions'' coverage is UNKNOWN, and the diagnostic is a wall of coverage gaps'
tags:
- system
- harness-script
created: 2026-11-22
entry_kind: friction
friction_kind: gate-too-strict
log:
- '2026-11-22 inbox created codescout:aa3454c4-0a4b-4366-80af-78f3a68c2c28'
session: aa3454c4-0a4b-4366-80af-78f3a68c2c28
severity: low
status_since: 2026-11-22
tool: bundled/fmt-mine.sh
---

**Tags (planned, the box has none yet):** system, harness-script

**See also:** `2026-11-21-fmt-mine-sh-in-format-mode-refuses-a-linked-worktree-that` (the same script, a different refusal).

**Observed 2026-11-22.** `./scripts/gate.sh` reported `GATE EXITS -> ... FMT=1 ... FMT_STATE=ownership-refused`. `./bundled/fmt-mine.sh` printed a block of about 28 lines for `src/librarian/tools/mv.rs`: `coverage gap: "..." (N occurrences)` rows (for example 71030 and 45535 occurrences) and `written by THIS session`, and it ended with `rustfmt --edition 2021 src/librarian/tools/mv.rs` "after coordinating ownership". It has no `--force`.

**What was true.** `git diff -U0 -- src/librarian/tools/mv.rs | grep -c '^@@'` showed hunks only at the three places I had written (8 hunks), and no other session's name was on the file. I ran `rustfmt --edition 2021` on that one file; the diffs it made were all inside my hunks, and the next gate read `FMT=0`.

**Why it is a friction.** The refusal is correct when a peer holds bytes in the file. Here the coverage was incomplete (UNKNOWN), not a peer's write, and the script gave no cheaper way to settle it than a hand-run `git diff` and `rustfmt`. The wall of coverage-gap rows hides the one line that says what to do.

**What I did not establish.** Whether the rows came from the recorder's blind spots for Codex and relative writes, or from a real second writer, and how often this refusal fires on a file only one session touched.
