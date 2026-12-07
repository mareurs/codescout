---
kind: entry
status: live
title: Would attaching a semantic search to a concept-shaped grep have shown the agent a file it then opened?
tags:
- probe
created: 2026-12-07
entry_kind: probe
log:
- '2026-12-07 live created codescout:e34a79d8-9715-4b16-862a-ad1d3ab66118'
status_since: 2026-12-07
topics:
- retrieval
---

**Measures:** For the greps agents ran in the last N days (`usage.db` `grep` and `run_command` rows plus `Grep`/`Bash` transcript calls the rows do not cover), would the concept-grep attachment have shown the agent a file it opened in its next K calls and the grep itself did not show? It replays every event through the real detector and the real semantic search (`codescout concept-replay`, one process, JSONL on stdin; the probe never reimplements a detector rule), then prints a grid over detector threshold 0.3..0.9 x floor {0.0,0.2,0.3,0.4,0.5}: fired count and rate, wins, precision, recall estimate, modelled attached bytes, split by source (`mcp_grep`, `run_command`, `transcript_grep`, `transcript_bash`), dropped events by cause, DETECTOR_VERSION, seed, and how many wins sit in a run of related greps (the v2 "repeat" signal question). Read-only on `usage.db`.

**Run:** `codescout py <attached script> simulate [--days 30] [--k 5] [--sample 500] [--seed 7] [--max-events N] [--out FILE]`; `--self-test` checks dedup, labels and hit parsing on an inline fixture. Needs `target/release/codescout` (or `CODESCOUT_BIN`) built with `concept-replay`. Full run over 30 days: about 5 minutes (64.7k events, 1.2k searched at ~0.15 s each warm); start it in the background. `--max-events N` runs a seeded random subset for a quick look and the report header then says PARTIAL.

**Know before you run it:** Win = an opened file is among the attached hits and not among the grep's hit files: a PROXY, because an agent opens a file for many reasons. History is biased toward what the agent found by grep; no search-by-description result was ever shown beside these greps. This project's agents use codescout heavily, unlike Harbor agents. The index is today's, not the one at grep time. A replay does not show whether an agent reads the attachment (the live mode of the spec does). **Recall and the vetoed/low-score extrapolation are ESTIMATES**: wins in a seeded random sample of vetoed/low-score events times population/sample, so a handful of sample wins (27 of 500 on 2026-12-07) carries a wide interval, and the sample's wins include events whose next files were opened for unrelated reasons, which inflates the missed count. **Scores:** the semantic search returns `score` only on a reranked or dense-only stack; on the default hybrid stack (RRF) no hit has one (0 of 1891 on 2026-12-07), so every floor column is identical there, and a floor read from a cross-encoder-reranked run (`CODESCOUT_RERANK=1`, ~40x slower) is not on the scale of a dense-only page. Hits without a score are kept at every floor. A replayed search that times out has no hits and counts as a non-win. A `tool_calls` row is anchored to its transcript by `tool_use_id`, else session + pattern within 5 s; rows with no transcript on disk (9,972 on 2026-12-07, mostly `repl_*` nested calls and sessions whose transcript is gone) are dropped, so the history is a subset. A `run_command` whose command the Rust parser does not read as a grep (25.7k of 64.7k) is dropped as not an event. Events with fewer than one next call or whose opened files are gone at HEAD are dropped and counted. Baseline 2026-12-07 (detector v1, K=5, seed 7): 36,097 labelled, 736 scored >= 0.3, 229 fired with hits, 20 wins (precision 9% +- 4), recall estimate ~1%.
