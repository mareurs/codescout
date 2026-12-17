---
kind: entry
status: dropped
title: '19.2% of the tool surface is bought for 38 calls, and the data cannot say whether those tools are dead or unrouted'
closed: 2026-12-17
created: 2026-08-18
entry_kind: friction
log:
- '2026-12-17 open -> dropped codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-3 — 19.2% of the tool surface is bought for 38 calls, and the data cannot say whether those tools are dead or unrouted

**Observed:** 2026-08-18, tool-surface audit.

**When:** Ranking compaction targets after joining the live `tools/list` payload against `usage.db`.

**Got:** Ten tools carry **11,299 characters — 19.2% of the per-request surface — for 38 calls in 30 days**. Four have *zero* lifetime calls: `onboarding`, `approve_write`, `call_graph`, `library`.

**Why this is not actionable as it stands:** zero calls is ambiguous. Either the tool is dead weight, or nothing routes to it. `src/prompts/README.md` rule 7 states the second reading outright — *"if a tool has near-zero calls despite being useful, the prompt isn't surfacing it"* — and trimming on the first reading saves bytes while foreclosing the fix. The usage data cannot separate the two, and no amount of re-reading it will.

**Severity:** med — 19.2% of a per-request surface, but acting on the wrong reading is worse than waiting.

**Status:** open — the 19.2% question is NOT settled, but the field experiment below is **superseded, closed 2026-08-18**, and the reading has changed.

---

### Outcome of the field experiment: superseded before it started

Hamsa audit **[[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]]** ran the controlled arms the same day, and they answered in an hour
what this two-week field study would have spent a fortnight failing to detect.

| arm | named `call_graph` |
|---|---:|
| base (no quickref lines) | **0/10** |
| treatment (lines shipped) | **0/10** |
| positive control (MANDATORY directive) | **10/10** |

The routing intervention was reverted in `89d32048`. Two consequences for this entry:

**The hypothesis this entry pre-registered was the wrong one.** [[knowledge-log-prompt-surface-compaction-session-log:F-3]] named three readings
of a null — unrouted, never-tempted, **substituted** — and tested only the first. The
arms point at the third: on a question where one hop is provably insufficient, twenty of
twenty runs reached for `references`, byte-identically, with and without the routing
line. That is a strong competing prior, not an ignorance of the tool — whose 1,060-char
description ships on every request and already says *callers (blast radius)*.

**The measurement design was also wrong in a way worth keeping.** This entry proposed a
naturalistic two-week window with `symbols` as a workload-presence control. That could
never have separated the three hypotheses either — it would have observed another null
and licensed nothing, exactly as the 30-day window before it did. A controlled arm with a
positive control settled it in three runs of ten. **Where a controlled arm is available,
a field window is the weaker instrument, not the more realistic one.**

What remains open is the original question for the other nine tools: 11,299 characters,
19.2% of the per-request surface, for 38 calls in 30 days. Nothing here authorises a trim
— a null still does not authorise a deletion — and the next move for any of them is a
controlled arm on a stimulus that tempts the tool, not another observational window.

---

### Pre-registration (written 2026-08-18, before any result)

**Hypothesis.** `call_graph` and `tree` score ~0 because `server_instructions` never routes to them, not because they are useless. The suggestive correlation: **no tool with zero lifetime calls is named anywhere in `server_instructions`.** `references` is named and has 129 calls; `call_graph` serves the same domain, is arguably more useful for impact analysis, is named nowhere, and has 0.

**Intervention.** Two quickref lines — `call_graph` and `tree` — landed in `ba16b16a`. Static slice 1,654 → 1,747 chars against its 1,900 cap. Live for the next **new** conversation against a rebuilt binary (`cargo rb`), not for a `/mcp` reconnect.

**Baseline, all four active `usage.db` files, to 2026-08-18:**

| project | call_graph | tree | references | symbols | total calls |
|---|---:|---:|---:|---:|---:|
| codescout | 0 | 10 | 129 | 2,614 | 25,826 |
| claude-plugins | 0 | 0 | 2 | 9 | 386 |
| prompt-engineering | 0 | 0 | 0 | 16 | 164 |
| researcher | 0 | 3 | 0 | 26 | 329 |

**`call_graph` is 0 across 26,705 calls in four projects** — including `researcher`, the most navigation-shaped workload available, whose second-most-used tool is `symbols`.

**Controls.** `symbols` is the workload-presence control (high volume: did navigation work happen at all in the window?). `references` is the same-domain control (already routed, so it calibrates what "routed and used" looks like). Neither is touched by the intervention.

**Metric.** Calls per tool with `called_at >= '2026-08-19'` — conservative, excluding the pre-change part of 2026-08-18.

```sql
SELECT tool_name, COUNT(*) FROM tool_calls
WHERE called_at >= '2026-08-19'
  AND tool_name IN ('call_graph','tree','references','symbols')
GROUP BY tool_name ORDER BY 2 DESC;
```

Run it against each of the four DBs; `codescout_sha` is available if the window needs tightening to specific builds.

**Decision rule, fixed in advance:**

| Outcome | Reading | Action |
|---|---|---|
| `call_graph` > 0 | it was **unrouted** | keep the lines; the 19.2% question resolves toward *route, don't trim*, and the other 8 tools get the same treatment before any trim |
| `call_graph` == 0 **and** `symbols` ≥ 200 | routed, navigation work happened, still unused | **evidence toward** dead weight — not a mandate; see the asymmetry below |
| `symbols` < 200 | the window contained no navigation workload | **inconclusive** — extend the window, do not conclude |

**Known weaknesses, stated up front rather than discovered later.** n ≈ 10 sessions over two weeks, one developer, one prompt surface, and 96.7% of all historical calls come from a single project. This design **cannot** separate "the tool is dead" from "this developer does not do impact analysis". It also cannot rule out that a quickref line is too weak an intervention where a worked example would not be.

**The asymmetry is the honest reading, and it is pre-committed:** a positive result is strong (something changed when only routing changed); a null result is weak. **A null must never on its own authorise removing a tool** — the same law as `reconnaissance-patterns` [[reconnaissance-patterns:R-3]] → [[reconnaissance-patterns-archived-entries:R-79]], this ledger's most-repeated: a search that finds nothing is evidence about the search, and a negative result does not authorise a deletion. Removal needs a positive finding, measured, and preferably a second independent signal.

**Fix idea / Pointer:** Re-run the query on or after 2026-09-02 and record the outcome against the table above. Spec: `docs/superpowers/specs/2026-08-18-tool-surface-budget-design.md` § Revisit-when. Intervention commit `ba16b16a`; gate `598b92f2`.

**Index row:** | F-3 | 2026-08-18 | med | prompt-surface | open | 19.2% of the tool surface is bought for 38 calls, and the data cannot say whether those tools are dead or unrouted — field experiment **superseded** by hamsa [[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]]'s controlled arms (0/10, 0/10, control 10/10); routing reverted in `89d32048`, evidence points at *substituted* not *unrouted* |

## Closed

Swept 2026-12-17 (D16). Obsolete: onboarding, approve_write and call_graph are gone from the surface. The question for the remaining tools is owned by the open A-57.
