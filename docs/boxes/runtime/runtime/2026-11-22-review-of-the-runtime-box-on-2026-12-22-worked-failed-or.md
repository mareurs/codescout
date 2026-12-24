---
kind: entry
status: blocked
title: 'Review of the runtime box on 2026-12-22: worked, failed or extend once'
created: 2026-11-22
entry_kind: decision
log:
- '2026-11-22 open created codescout:a9feb838-baf7-46d9-b01c-80a39ee1f6d5'
- '2026-12-24 open -> blocked codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
revisit_by: 2027-01-23
status_since: 2026-12-24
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

## 30-day review (2026-12-24)

**Measurement:** [[2026-12-24-runtime-experiment-numbers-2026-12-24-30-days]] (window `2026-11-25` to `2026-12-24`, 30 UTC days).

**Evaluation against the pre-registered rule:**
- **Worked? No (1 of 3 criteria passed):**
  1. *Emergence (`>= 1` grown box):* **not met** — `0` grown boxes (`1` entry promoted out of `runtime/runtime`: [[2026-11-27-e7c-2-task-4-residuals-cli-move-rows-a-trivial-door-row-a]]; `0` `not_a_box` decisions).
  2. *Closure (net open did not rise in `3` of `4` weeks):* **not met** — entering the window on `2026-11-24`, net open was `13`; across the `5` ISO-week spans (`3` full ISO weeks `W49`–`W51` plus clipped `W48` and `W52`), net open rose in `3` spans and fell in `2` (`1` of `3` full ISO weeks; `1` of the first `4` spans): clipped `2026-W48` (Nov 25–29): opened 9, closed 2, net open `20` [rose `+7` from `13`]; `2026-W49`: opened 2, closed 1, net open `21` [rose `+1`]; `2026-W50`: opened 6, closed 7, net open `20` [fell `-1`]; `2026-W51`: opened 14, closed 5, net open `29` [rose `+9`]; clipped `2026-W52` (Dec 21–24): opened 0, closed 1, net open `28` [fell `-1`].
  3. *Navigation (`>= 50%` root-first sessions):* **met** — `458 / 612` sessions (`74.8%`) opened the root view first (`185` `call:box` unknown-collection refusals; `0` legacy `memory(box="runtime")` rows).
- **Failed? No:** net open did not rise in every week (`W50` and `W52` fell), and `16` of `31` entries opened in the window (`51.6%`, above the `< 10%` failure threshold) were closed.

**Verdict:** **Extend by 30 days once, with a named change** (single permitted extension; final review due **`2027-01-23`**).

**Named change for the 30-day extension (`2026-12-24` to `2027-01-23`):**
1. **Weekly `runtime/runtime` stale-triage & promotion sweep alongside `codescout box runtime/runtime measure`:** sweep `open` entries past `stale_after` (`30d`) out of `runtime/runtime` — closing completed items and promoting domain residuals/follow-ups to `runtime/residuals` or their owning box rather than letting batch work-stream leftovers accumulate in the root ledger (directly targeting the `W51` `+9` net-open spike and the `8` stale `2026-11-23` open entries: `4` `bundled-folder`, `3` `door-rows`, and `1` `tracker-conventions-cut`).
2. **Explicit box-candidate disposition at `candidate_min: 5`:** whenever `codescout box check` surfaces a `runtime/runtime` topic cluster of `>= 5` entries, record an explicit disposition in the same hygiene pass — either grow a collection carrying `**Grown from:** [[runtime-runtime]]` or record a `not_a_box` decision in `runtime/runtime` (directly targeting `grown boxes: 0` and `rejected candidates: 0`).
