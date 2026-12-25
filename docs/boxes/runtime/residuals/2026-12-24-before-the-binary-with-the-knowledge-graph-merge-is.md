---
kind: entry
status: done
title: 'Before the binary with the knowledge graph merge is installed: time box decisions, find, show and check on a release build against 99589bf36'
closed: 2026-12-25
created: 2026-12-24
entry_kind: residual
log:
- '2026-12-24 open created codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
- '2026-12-25 open -> done codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
status_since: 2026-12-25
---

**Why:** the merge 1a9bbd303 is on `experiments`; the installed binary (`99589bf36`) is older. In usage.db of 2026-12-24, box calls from the branch's worktree with the branch's build took 20 to 141 s (`show` 141 s, `check --garden` 96 s, `find` 77 and 93 s, `decisions --judged` 53 to 66 s).

**Not proof of a regression:** the one branch build I timed myself was a 488 MB debug build. `box decisions` took 55 s on it (second run) and 1.3 s on the installed release binary, in the same worktree. The profile of the build behind the usage.db rows is not known.

**Do:** build release, run each verb twice in the main checkout with both binaries, compare the second runs. Replay then too the bug 2026-12-24-mcp-tool-call-content-fails-to-match-anchored-box-entries, whose fix 3661a76ef is also not in the installed binary.

## Now

The slowdown is fixed on `experiments` (2026-12-25), so speed no longer blocks the install. What is left is 0.2 to 0.5 s a call over the installed `99589bf36`. Numbers: [[2026-12-24-knowledge-graph-merge-box-reads-are-2-to-60-times-slower]]. The install waits for the operator. The full gate has not run on this tree; it runs before `rb.sh`.

**A second point for the install:** the merge moves the derived index from schema 4 to 5. Tested on a clone: once the new binary has rebuilt the index, `codescout call doc` of the old one is refused ("was made by a newer codescout than this one"); `box list` and `box decisions` of the old one still answer. So a server that started before the install will probably be refused too, until its session reconnects (`/mcp`). Going back to the old binary needs the index deleted and rebuilt (10 to 140 s per repository here).

**After the install:** replay the worktree delivery fix 3661a76ef.

## Closed

The operator installed the binary of bf4a102c7 with `rb.sh` on 2026-12-25 at 08:26. Timing: see the closed speed bug. Replay of 3661a76ef passed: a fresh server of the new binary, `read_file` of `.worktrees/<wt>/scripts/gate.sh` from the main checkout, delivers the 2 anchored entries and the spec; the old binary 99589bf36 delivers none for that path.

**The full gate has no result on this tree.** Run 1 was cut from outside at test 14209 of 15180, run 2 was stopped at 8897 on the operator's word; neither had a failure up to there. The next gate on `experiments` covers it.
