---
kind: entry
status: adopted
title: How much tool-surface headroom must project 2 free, and which rule says an action leaves MCP?
closed: 2026-11-18
created: 2026-11-18
entry_kind: question
log:
- '2026-11-18 open created codescout:305b2f32-c048-42f9-a16d-0fdd4ef56073'
- '2026-11-18 open -> adopted codescout:65d9443f-3f79-48a6-b3a9-0aaf1d44c2d2'
source: docs/superpowers/specs/2026-11-17-python-script-runner-design.md
status_since: 2026-11-18
when: now
---

**Question for the operator:** how much tool-surface headroom must project 2 free, and for what use? The answer picks the rule.

**Rests on:** [[2026-11-18-what-each-doc-action-costs-in-the-mcp-tool-surface-per]] and [[2026-11-18-project-2-has-a-baseline-but-no-decision-rule]].

**Today:** the surface is 57444 of 57574 characters, so the headroom is 130 (measured at 43b818729). The test comment says a raise of the budget needs a harness reason, and the budget is not to be raised to pass a red.

**Proposed rule (a proposal of the session, not a decision).** An action of `doc` leaves the MCP tool list when all four hold:

1. It had under 1% of the `doc` calls through MCP in a 14-day window (under 61 of 6130 calls on the last window).
2. `codescout call doc --schema` still shows its arguments, and `get_guide("scripting")` names the path.
3. Its freed characters are measured with `tool_surface_report_lengths` on an edited schema, not only computed.
4. After the change, a second `codescout box residuals measure-usage` shows no growth of failed calls for that action. If it grows, the action returns.

**Amendment to rule item 1 (same day, from the addendum of the experiment):** count sessions, not calls. Six sessions made 71.8% of the `doc` calls, so a share of calls is a share of those six. The rule item becomes: at most 2 sessions called the action in the window. On the data of the window: graft, state_at, rekey_prefix and gather (0 sessions), event_list, augment, list_stale, link and graph (1), and update_entry (2) pass. `event_create` (4 sessions, 2 outside the top six) and `delete` (4, 3) do not pass without a judgement. Set A below is unchanged by this: its nine actions all had at most 1 session. Set B holds only if `event_create` is judged by hand.

**The answers and what each costs:**

- **A. Free about 2400 characters (the nine actions with at most 3 calls):** small risk, because the actions are almost unused here. The gain is 18 times today's headroom. It does not make room for a large new parameter. Reversible: the actions come back by one revert.
- **B. Free about 4800 (add `update_entry` and `event_create`):** `event_create` had 39 calls in 14 days, so some sessions will meet a missing action and must read `get_guide("scripting")`. It is the first step that costs a visible change of habit.
- **C. Free about 7900 (add `append_entry` and `move`):** these two had 362 calls. Rule item 1 does not allow them. They would need a different argument: that `codescout py` is the better way, and the measurement does not show that yet (61 runs from 7 sessions).
- **D. Leave `doc` as it is and trim `librarian` (10178) or the descriptions:** no use of `doc` changes. It does not use the `codescout py` path that project 2 was meant to push.

**My recommendation:** A, then measure again. It meets rule item 1 on the data we have, and it moves nothing that the 131 sessions of the window used.

**Answered (operator, 2026-11-18):** in steps. See [[2026-11-18-project-2-goes-in-steps-and-the-door-records-usage-first]]. Answer A is the first removal, after the door records usage.

**Promoted to:** [[2026-11-18-project-2-goes-in-steps-and-the-door-records-usage-first]]

**Not decided:** the 1% threshold and the 14-day window are my choices. The measurement is of this machine only.
