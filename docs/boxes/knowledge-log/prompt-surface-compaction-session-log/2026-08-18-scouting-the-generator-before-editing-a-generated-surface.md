---
kind: entry
status: done
title: Scouting the generator before editing a generated surface caught a recommendation with no implementation
closed: 2026-08-18
created: 2026-08-18
entry_kind: win
status_since: 2026-08-18
archived: 2026-12-01
---

## W-1 — Scouting the generator before editing a generated surface caught a recommendation with no implementation

**Observed:** 2026-08-18, prompt-surface audit. Recon invoked after the baseline report was delivered and before any compaction edit.

**Pattern:** When a compaction/refactor target is identified from a **generated** surface (an MCP `tools/list` payload, a rendered template, a compiled schema, an API response), read the code that generates it before proposing the remedy. Measuring the artifact establishes *cost*; only the generator establishes *authorship*, and the remedy follows from authorship.

**Counterfactual:** Without the scout, recommendation #2 — "dedupe the `workspace` param across 24 tools, free 5.2 KB, zero eval risk" — would have gone forward. There are three concrete costs it would have incurred:

1. **No valid implementation.** A subagent briefed to "remove the 23 duplicate copies" would have found one `json!` literal in `inject_workspace_param` and either stalled or invented a change nobody asked for. Per the project's own dispatch rule, that is a controller defect, not a subagent one.
2. **A miscommunicated risk profile.** It was sold to the user as the zero-judgement item to do first. It is in fact the item with the widest blast radius per byte — one string that renders into 24 advertised schemas.
3. **A better lever stayed hidden.** Reading `src/server.rs:1024` surfaced `t.pinnable()` as the actual gate. Auditing which tools genuinely need a workspace pin removes whole 259-byte blocks rather than trimming one shared sentence — strictly better, and invisible from the wire dump.

**Confirming data points:**
1. [[knowledge-log-prompt-surface-compaction-session-log:F-2]] (this session) — wire-vs-source misread on `workspace`, caught pre-edit.
2. [[knowledge-log-prompt-surface-compaction-session-log:F-1]] (this session) — the same scout pass, run against `append_entry`'s runtime hint rather than its schema, found `anchor_heading` implemented at `append_entry.rs:34` and absent from the advertised schema. Reading only the advertised surface would have concluded the hint was advertising a nonexistent param; reading only the source would have missed that it is unadvertised. **Both surfaces were needed to state the defect correctly** — which is the same lesson from the other direction.
3. Also this session: two auto-injected guides (`tracker-conventions` 23.2 KB, `librarian` 20.5 KB) were observed firing first-hand rather than inferred from `relevant_guide_topic()` source, confirming the 43.8 KB per tracker-touching session that the baseline predicted.

**Impact:** med — prevented one unimplementable recommendation and one mis-stated risk profile; surfaced a strictly better lever.

**Promote-when:** A second session catches a generated-surface-vs-generator inference error pre-edit. At two datapoints, promote to `docs/trackers/reconnaissance-patterns.md`'s seven-laws distillation as a named clause under law A ("Ground truth is the artifact") — specifically that a *generated* artifact is ground truth about cost and about nothing else.

**Status:** validated

**Index row:** | W-1 | 2026-08-18 | med | Scout the generator before editing a generated surface | Would have shipped a "free mechanical dedup" with no valid implementation | validated |
