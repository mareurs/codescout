---
kind: entry
status: done
title: 'Ruling needed before about 2027-01-10: what a FAIL of S2 rule (e) means for the delivery of anchored entries at the edit'
closed: 2026-12-27
created: 2026-12-27
entry_kind: question
log:
- '2026-12-27 open created codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
- '2026-12-27 edited:topics codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
- '2026-12-27 open -> done codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
status_since: 2026-12-27
topics:
- measurement
---

**Question for the operator:** when S2 rule (e) of [[2026-12-21-s2-experiment-anchored-box-entries-arrive-at-the-edit]] reaches 150 combinations in both groups and the lift is under 15 points, what happens to the `anchored-entries` engine?

**Why now:** the ADR says what counts as a pass and when it is read (about 2027-01-10, `revisit_by: 2027-01-15`). It does not say what a FAIL does. An answer chosen after the ruling is read is not fixed in advance.

**Evidence:**
- Last figures (2026-12-20): 55 delivered and 105 not-delivered combinations; read before the edit 3.6% against 1.0%; lift +2.7 points. A FAIL is the likely result, so this answer is not fully blind.
- Rule (e) counts whether the session opened the entry. The ADR states the limit itself: a title written as a rule can be used without opening it, so (e) can fail while delivery helps.
- A small test of behaviour, not of reading (another repository, 2026-12-25, Sonnet, 12 sessions): a fresh session named the right next step in 0 of 6 without an anchored rule and its pointers, and in 6 of 6 with them. Three of the six got the rule from the delivered block, three from a grep.
- Cost is small: 1,727 B on average for each pair that got a delivery (rule (b), limit 2,048 B).

**Options:**
- **A. Turn the engine off.** Simplest, and it follows a strict reading of the rule. Cost: a mechanism with some sign of use is lost because of a proxy that is known to undercount.
- **B. Keep the engine as it is, build nothing more on it, and let one test of behaviour decide.** Delivery on for a random half of the runs of fixed tasks; counted is whether the edit follows the entry. No lift there: the engine goes. Cost: one more measurement; the post-S2 path delivery ([[2026-12-24-activate-post-s2-kg-path-delivery-enrichment-in-emitters-rs]]) stays off until then.
- **C. Keep it for good, on cost alone.** Cost: the rule that was fixed in advance then decided nothing.

**Recommendation:** B.

**What a yes to B starts:** an amendment of the ADR with this meaning of FAIL, committed before the ruling is read, and a pre-registration of the test with its cost. Nothing changes in the engine.

## Closed

Option B, answered 2026-12-27 for the operator by their delegate: a FAIL of (e) keeps the engine as it is and lets one test of behaviour decide. Written into the ADR 2026-12-21-s2-experiment-anchored-box-entries-arrive-at-the-edit before (e) ruled; the test is pre-registered in quality/probes 2026-12-27-does-an-edit-follow-an-anchored-rule-more-often-when-the.
