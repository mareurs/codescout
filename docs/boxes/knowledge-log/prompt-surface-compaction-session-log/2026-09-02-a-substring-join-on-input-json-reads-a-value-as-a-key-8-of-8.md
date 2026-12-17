---
kind: entry
status: promoted
title: A substring join on `input_json` reads a value as a key — 8 of 8 "instances" were searches for a symbol named `project_id`
closed: 2026-12-17
created: 2026-09-02
entry_kind: win
log:
- '2026-12-17 open -> promoted codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## W-15 — A substring join on `input_json` reads a value as a key — 8 of 8 "instances" were searches for a symbol named `project_id`

**Valid:** dated 2026-09-02

**Observed:** 2026-09-02, full-surface review, joining the live `tools/list` dump against `usage.db` to check whether the activation banner's `project:` instruction had misdirected any `symbols` call.

**Pattern.** A `LIKE '%"project"%'` on `input_json` returned **8** `symbols` calls and read, for about a minute, as eight field instances of a silent-drop defect — a number that would have gone straight into a bug file's Symptom section with a query beside it to make it look derived. Reading the eight rows: every one was `{"name":"project_id",…}` or `{"query":"project_id"}` — searches *for a symbol called* `project_id`, not a `project` param. Real count: **0**. A second join the same hour did the same thing in the other direction: `LIKE '%state_at%'` over `artifact` calls matched **48** rows, 47 of them tracker *bodies* mentioning `workspace_state_at`; the real `state_at` call count was **1**.

Both are the shape `scripts/probe_tool_surface.py`'s docstring already warns about — a query that returns a plausible number rather than an error — but at a level the probe's traps do not name: **a substring match on serialised JSON cannot tell a key from a value.** The remedy that worked was not a cleverer pattern (`'%"project":%'` still matches a *value* of `"project":` inside a body string); it was reading the rows before publishing the count, which cost one `SELECT … LIMIT 10`. Where the join is load-bearing, `json_extract(input_json, '$.project')` is the key-level form and is what the next such query should use.

**Counterfactual.** Without the row read, the `activation-banner` bug file would have opened with *"8 field instances in 30 days"* — a false severity, in a file whose whole point is that a surface says one thing and the tool does another.

**Confirming data points:** the two joins above, same session, opposite directions (false positives on a param key; false positives on an action value).

**Impact:** medium — no wrong number shipped, but it was one paste away, and the query looked like evidence.

**Promote-when:** a third usage.db join is caught reading a value as a key. Then add `json_extract` as the prescribed form to `scripts/probe_tool_surface.py`'s docstring traps and to `docs/PROBES.md`'s usage.db row.

**Status:** open — two datapoints, awaiting the third.

**Index row:** | W-15 | 2026-09-02 | med | A substring join on `input_json` reads a value as a key — join on the key (`json_extract`) and read the rows before publishing a count | A bug file would have opened with "8 field instances in 30 days" for a defect with 0 real ones; a second join the same hour read 48 for a real count of 1 | open |

## Closed

**Promoted to:** docs/boxes/system/debug/2026-11-22-like-over-serialised-json-cannot-tell-a-key-from-a-value.md
