---
kind: entry
status: open
title: 'Review of the runtime box on 2026-12-22: worked, failed or extend once'
created: 2026-11-22
entry_kind: decision
log:
- '2026-11-22 open created codescout:a9feb838-baf7-46d9-b01c-80a39ee1f6d5'
status_since: 2026-11-22
topics:
- runtime-experiment
---

The runtime box shipped on 2026-11-22 (branch merge c0d6880b5, spec docs/superpowers/specs/2026-11-22-default-box-design.md, D7). This decision sets its review.

**Review date:** 2026-12-22 (30 days after the ship date).

**How to measure:** run `codescout box runtime measure`. It files one `measurement` entry with its method, window and blind spot. Run it once now for the baseline, and then once a week. `--dry-run` prints the numbers without filing.

**What is measured:**
- New boxes emerge: boxes with `**Grown from:** [[runtime]]`, entries promoted out of `runtime`, and `not_a_box` decisions.
- Open entries get closed: entries opened and closed per week, the age of the oldest open entry, and the net open count.
- The agent finds its way: the share of sessions whose first `call:box` row is the root view, `call:box` rows that refuse an unknown key, and `memory` rows with `box: "runtime"`.

**Rule (the writer's proposal; the operator may change the numbers):**
- Worked: at least one box grew out of `runtime`; the net open count did not rise in 3 of the 4 weeks; at least half of the sessions that call `codescout box` start at the root view.
- Failed: the net open count rose in every week and fewer than 10 % of the entries opened in the window were closed.
- Anything else: extend by 30 days once, with a named change.

**Blind spot:** the count of "where should this go" in transcripts is a manual probe and is not in `measure`. The thresholds are guesses; the rule exists so that the review is not a judgement after the fact.
