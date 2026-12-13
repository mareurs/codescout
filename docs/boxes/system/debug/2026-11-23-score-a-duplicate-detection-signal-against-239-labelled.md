---
kind: entry
status: current
title: Score a duplicate-detection signal against 239 labelled pairs of box entries and old bug files
blind_spot: 'The labels are model output that the operator has not reviewed. The pair sets are not random: round 2 and 3 picked 9 pairs by a body link and 69 by title embedding. Only 12 `same` pairs in round 2 once the process links are left out, so a threshold tuned on them does not hold (round 4). The scripts keep scratchpad paths.'
created: 2026-11-23
entry_kind: recipe
log:
- '2026-11-23 current created codescout:0bed4486-6e89-40e4-a3bd-d29d9c5c4294'
needs: uv with fastembed and numpy for the MiniLM scripts; the llama-server at 127.0.0.1:48081 (CodeRankEmbed) for a3v2_coderank.py and a3v3_build.py; minutes; new labels need three Opus subagents
question: Does a signal of two entry titles (or titles plus the start of the body) tell a duplicate from a neighbour, and at what threshold?
run: python3 -I a3v2_score.py <dir> and python3 -I a3v2_coderank.py <dir>, from docs/research/data/2026-11-23-duplicate-pairs/
source: docs/trackers/memory-architecture-session-log.md#F-12
status_since: 2026-11-23
verified_at: 2026-11-23
---

Pairs of titles, a signal (the words rule of `related_by_words`, or an embedding), and labels from the bodies. Task A3 of the repo-memories plan used them; the result is F-12 of `docs/trackers/memory-architecture-session-log.md`.

**Data.** `docs/research/data/2026-11-23-duplicate-pairs/pairs.json`, committed in 85888f743, 239 rows. Each row: round, titles `a` and `b`, entry keys or paths, `words_rule` (what `related_by_words` said), the cosines that were measured (`cos_minilm_*`, `cr_*` for CodeRankEmbed), `label` (`same`, `related` or `distinct`), `confidence`, `reason`.
- Round 1: 40 pairs (box titles only, MiniLM). Round 2: 122 pairs from a pool of 885 records (every box entry and the 584 files of `docs/issues/`), with the CodeRankEmbed cosines of round 3 on the same pairs. Round 4: 77 held-out pairs, thresholds fixed first.
- `process_link: true` marks a feedback finding and the issue filed from it. Score with and without them.

**Score a new signal.** Add a column to every row, then compute, per round, the precision and recall of `label == same` at the thresholds you fixed before looking. Round 4 is the held-out set: do not tune on it.

```bash
# the scripts are in the data folder; they hold absolute scratchpad paths in `S`, change them
python3 -I a3v2_score.py <dir>          # words rule and MiniLM, with and without the process links
python3 -I a3v2_coderank.py <dir>       # CodeRankEmbed: title, +200, +800, +2000 body characters
python3 -I a3v3_build.py <dir>          # draw a new held-out sample (excludes round 2 pairs)
```

**New labels.** Give three Opus subagents about 40 pairs each, from `a3v3_part*.json`-shaped files (n, titles, repo-relative paths, statuses). The brief: judge from the first 80 lines of both bodies, three labels, no access to the scores. The definitions are in F-12.

**Result to beat (rounds 2 to 4, without the process links).** Words rule: precision 0.17, recall 0.67. CodeRankEmbed on title plus 200 body characters: area under the curve 0.89 in round 2, but 2 of 38 `same` at cosine >= 0.62 on the held-out round (11 of 38 `same` or `related`).
