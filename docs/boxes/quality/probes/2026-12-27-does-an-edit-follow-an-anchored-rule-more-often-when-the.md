---
kind: entry
status: live
title: Does an edit follow an anchored rule more often when the rule is delivered at the edit? (pre-registration, run only if S2 rule (e) fails)
tags:
- probe
created: 2026-12-27
entry_kind: probe
log:
- '2026-12-27 live created codescout:097928bc-cddd-4b86-94ea-4b1edcde9ae7'
status_since: 2026-12-27
topics:
- anchored-specs
---

Pre-registered 2026-12-27, before S2 rule (e) is read and before any run. Made larger the same day, still before any run, when the operator approved up to 100 USD: 20 items instead of 12, a gate of 15 points instead of 20. It decides what [[2026-12-21-s2-experiment-anchored-box-entries-arrive-at-the-edit]] leaves open when (e) fails.

**Measures.** Whether a fresh session's edit does what a rule anchored at the edited file asks, with the rule delivered and without. Rule (e) counts whether the entry was opened; a title can be used without opening it.

**When it runs.** Only when (e) has ruled and failed. If (e) passes, this entry is retired unrun.

**Items.** At least 40 candidates, at most two for each rule. A rule is a live law or accepted ADR anchored at a code file; a candidate is a task that names the file and the change and does not name the rule, the box or that a rule exists. Each item has a check by script over the diff: did the edit do what the rule asks. No model judges. Tasks and checks are committed before the first run. A rule whose check cannot be written as a script is not an item.

**Arms.** ON: a clone at one commit. OFF: the same clone with the `anchors:` lines of that one entry removed, so the entry can still be found by a search and only the delivery is missing. The engine is not changed. Fresh sessions, Sonnet, project settings only, codescout as the only tool server, each run in its own clone.

**Room to help.** One OFF run for each candidate. A candidate stays when that run breaks the rule; the first 20 that stay, in the committed order, are the items. These runs do not count later. With 12 to 19, the test runs with those. Fewer than 12: the test cannot show a difference; the numbers go to the operator and the engine stays as it is until they decide.

**Main run.** 20 items, both arms, 3 repetitions: 120 runs.

**Gate, one outcome.** The share of runs that follow the rule, ON minus OFF, is at least 15 points, the threshold of rule (e) itself, and a one-sided permutation test within items gives p < 0.05.
- Gate met: the engine stays, and the path delivery after S2 ([[2026-12-24-activate-post-s2-kg-path-delivery-enrichment-in-emitters-rs]]) may be taken up.
- Gate not met: the engine is turned off, and that path delivery is dropped.

**Reported, not a gate.** In how many ON runs the block arrived before the first edit (below 90% the instrument is broken: repair it and start again), in how many OFF runs the session found the rule by itself, tokens and cost for each arm.

**Stopping.** After each repetition: stop when the gate can no longer be met. If the cost cap ends the run after two whole repetitions, those two are scored by the same gate; with fewer there is no result.

**Cost.** Not measured yet. Twelve similar sessions with small edits cost 2.26 USD together, 0.19 each; real edits will cost more. Four trial runs on tasks that do not count set the figure first (cap 4 USD). Then at most 1 USD for each run and 100 USD in all, trial included. The operator approved this on 2026-12-27; the run needs no further question under that cap.

**Know before you run it.**
- Power, simulated with the attached `power.py` (500 simulated runs for each case): with OFF at 30%, a true lift of 20 points passes the gate 68% of the time, 30 points 94%, 40 points 99%; no lift, 3%. A real help under about 15 points will mostly be missed, and the engine then goes.
- The items are those that a session gets wrong without the rule. The result says whether delivery helps there, not how often that happens in daily work.
- The block cuts a title at 50 bytes since `849bac4c4`. The test uses the block as it is live.

**Run.** Nothing to run yet: the tasks, their checks and the runner are written when (e) fails.
