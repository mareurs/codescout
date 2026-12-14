---
kind: entry
status: live
title: Does the wrong claim of a recon friction bring its contradicting file into the top 5? (stage 1, labels v1, 33 cases, pre-registered)
tags:
- probe
created: 2026-12-14
entry_kind: probe
log:
- '2026-12-14 live created codescout:b9aa3094-efaa-4b75-96cd-b870133c0f3f'
source: scripts/evals/recon-friction-replay/replay.py
status_since: 2026-12-14
topics:
- semantic-search
- recon
---

**Status: pre-registered 2026-12-14, before any search of this probe.** No `search_by_description` call has been made with these labels.

**Measures:** For each of 33 `friction` entries of `codescout/recon` (plan drifts: a plan said one thing, the code another), whether the plan's wrong claim, used as a query, brings a file that contradicted the plan into the top 5 of `search_by_description`, and whether a lexical baseline (git grep on the query's tokens) already finds that file. Stage 1 of `docs/superpowers/specs/2026-12-14-recon-friction-semantic-search-replay-design.md`.

**Labels:** `labels.json`, 33 labels (4 of 37 candidates skipped by the labelers: the contradicting file was not among the cited paths). 12 labels are `self_named` (a truth file's name or stem occurs in the query). **SHA-256: `39bf59b378135a10f9fc6774da6d01d11c62545dafeefbac40649b9c7b771917`.** Written by four Opus subagents from the entry text alone, each given one batch of the 37 candidates, with search tools forbidden; their transcripts show no `search_by_description` or grep call. The file is kept outside the repository until the reveal.

**Run:** `python3 -I scripts/evals/recon-friction-replay/replay.py run labels.json --root /home/marius/work/claude/codescout --json`, three times. The script sits in `scripts/evals/` because `tests/test_recon_friction_replay.py` loads it by path. It needs the index of the root checkout.

**Rule, fixed now:**

- Hit = the first truth file is within the top 5 (limit 10, docs off). Win = a hit whose truth file is not among the lexical hits. Self-win = a win of a `self_named` label.
- A label whose truth files are all absent from the checkout is dropped and counted; it is not a miss.
- Headline numbers: hit@5 with its Wilson 95% interval, wins, self-wins, wins excluding self-wins. MRR is not reported: ranks moved by one place between runs of the gold probe.
- Stage 2 (a replay at the git sha before each correction) goes ahead only if at least 5 cases are wins excluding self-wins. This threshold is the author's call, made before the data. Otherwise report and stop.

**Does not check:** the index at the time of the friction (today's index is used); the quality of a hit beyond its path; frictions without a cited code path (24 of 61); labeler error (two labels cite a plan document as the truth file); whether an agent would have read the hit. The frictions are plans that failed, so they are a biased sample.

**Known weakness, stated before the run:** 12 of 33 queries name a truth file or its stem, so they are close to self-wins by design. The count of wins excluding them is the one that matters.

**Correction after the run (2026-12-14):** the `self_named` flag matched a truth file's stem as a substring, so 11 of the 12 flagged labels matched a generic word (`update`, `write`, `index` ...) and only one, `schema.sql`, named its file; it was dropped. The weakness above was therefore not real: after the fix no scored query names its truth file. The result is in [[2026-12-14-recon-friction-replay-stage-1-hit-5-9-30-by-chunk-rank-and]].
