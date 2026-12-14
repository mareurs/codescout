---
kind: entry
status: live
title: Does search_by_description put an expected file in the top 5 for a concept question? (gold set v1, 18 questions)
tags:
- probe
created: 2026-12-14
entry_kind: probe
log:
- '2026-12-14 live created codescout:b9aa3094-efaa-4b75-96cd-b870133c0f3f'
source: run.py
status_since: 2026-12-14
topics:
- semantic-search
---

**Measures:** For each question of a gold set, whether one of the expected files is among the first 5 results of `search_by_description`, and at which rank. It reports recall@5 and MRR per workspace, the denominator, and each miss with its rank. Gold set v1 holds 18 questions: 6 each for `codescout`, `eduplanner-ui` and `eduplanner-mobile`.

**Does not check:** The quality of the returned snippet. Ranks beyond the limit of 10. Questions outside the gold set. Recall of the docs side (`include_docs` is false). A gold set that favours the tool: the expected files were fixed from the file tree, by one author, before the first run, so the set may not match what real agents ask.

**Run:** `python3 run.py gold.json --root codescout=<checkout with an index>` (add `--json` for a record). The script starts `codescout start` per workspace over stdio, so it needs a built index for each project and `codescout` on PATH. It refuses to run when an expected path is missing from the checkout: fix the checkout, never the gold set. Run it three times and quote the range of MRR.

**Blind spots, measured 2026-12-14:**

- **Chunk rank, not file rank.** One file can fill several of the first results, so a rank counts chunks. The same run twice gave ranks that moved by one place, for example `[1,None,None,2,4,5]` then `[2,None,None,3,4,5]`, and MRR 0.325 against 0.214 for `codescout`. Recall@5 was identical in three runs (11/18). Trust recall@5; quote MRR as a range.
- **A large answer is a buffer, not a list.** When the answer is over about 9 KB the tool returns `{output_id, summary, hint}` and no `results`. A first version of this script read that as a miss and reported 5/18. The script now reads `$.results[*].file_path` from the buffer. A new client of this tool must handle the envelope.
- **No git head for `mirela`.** The folder is not one checkout, so the run records `head unknown` for its projects. Note the index state by hand.
- **The index lags HEAD.** The `codescout` index was 4 commits behind when v1 ran. A different index commit changes the numbers.

**Baseline v1 (2026-12-14, build 172492316):** recall@5 11/18 in all three runs: `codescout` 4/6, `eduplanner-ui` 3/6, `eduplanner-mobile` 4/6.
