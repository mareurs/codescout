---
kind: entry
status: wontfix
title: 'read-only write refusal: the repeats are sibling calls of one parallel turn, not retries after reading (corrects the first measurement; recovers with workspace= next turn)'
closed: 2026-11-28
created: 2026-11-23
entry_kind: friction
friction_kind: other
log:
- '2026-11-23 inbox created codescout:ab5874e5-66de-42da-9a88-16ee3bebe252'
- '2026-11-28 inbox -> wontfix codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
session: ab5874e5-66de-42da-9a88-16ee3bebe252
severity: low
status_since: 2026-11-28
tool: edit_file
---

Measured 2026-11-23 on usage.db, whole retained window (since 2026-11-09), err_family write_blocked_read_only: 47 refusals; every message carries the workspace= and ack remedies. CORRECTION (same day): 11 refusals were followed by another refusal as the next call of the session. I first read 10 of them as retries after reading, because the next call's started_at was not before the error's called_at. That test is invalid for parallel calls: the server handles sibling calls of one assistant turn one after another, so a later sibling starts after an earlier one returned. The transcripts say otherwise: of 9 refusals read in 2 conversations (subagent and main transcripts), 7 were sibling edit_file calls issued in ONE assistant turn (shared message id; five at 2026-11-19 06:51, two at 2026-11-22 09:30), and the next turn replayed the first edit with workspace= added; the other 2 were single refusals followed at once by the same call with workspace=. No unchanged retry after reading was found (0 of 9). Retry-after-reading is not shown. Of the next calls, 25 of 47 carried workspace= (the remedy agents use); none carried ack. Last 7 days: 26 refusals in 11 sessions, immediate-repeat rate 0.308 (friction-probe.py --days 7), the highest of any family with n >= 5. docs/trackers/frictions/healthy-gates.md judged this family healthy at n=4 ('each recovered in one call'): the high immediate-repeat rate is mostly parallel batches into a blocked project; the agent recovers with workspace= on the next turn, so the family stays healthy by that measure (the only observed cost is the batch itself: the first refusal reaches the agent after the siblings were sent). Not known: 2 of 11 repeats were not read, and whether a shorter message that leads with workspace= would change it. The text is in src/util/path_security.rs:1413. Query: tool_calls where err_family='write_blocked_read_only', next call by session_id and id.

## Closed

The refusal at src/util/path_security.rs (ActivatedReadOnly arm, ~1405-1418) leads with the per-call workspace= pin and gives re-activation second. The test read_only_refusal_offers_the_per_call_pin_before_reactivation (~4285) asserts that order with find() positions. The sibling-call batch cost the entry measures remains, but the agent recovers on the next turn.
