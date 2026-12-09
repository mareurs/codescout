---
kind: entry
status: open
title: 'Task A3 measured: title words and title embeddings do not separate duplicates from neighbours; the first 200 characters of the body help'
created: 2026-11-23
entry_kind: friction
status_since: 2026-11-23
---

## F-12 — Task A3 measured: title words and title embeddings do not separate duplicates from neighbours; the first 200 characters of the body help

**Valid:** dated 2026-11-23

**Observed:** Plan task A3 expected about 40 title pairs that the operator labels. It ran in two rounds, both labelled by Opus subagents from the entry bodies (the operator delegated the labelling). Round 1 had 40 pairs and only 2 `same`: too few, and both were already marked `duplicate`. Round 2 drew a pool of 885 records (every box entry, archived ones too, and the 584 files of `docs/issues/`) and 122 candidate pairs: 9 from explicit `duplicate of` links, 69 top pairs by title embedding, 24 pairs that only the words rule flags, 20 controls. Three labellers split the pairs and judged from the first 80 lines of both files, with `same`, `related` or `distinct`. Result: 22 `same`, 10 `related`, 90 `distinct`. The embedding is `all-MiniLM-L6-v2`, not the project's `CodeRankEmbed`, which could not run here.

**Ten of the 22 `same` pairs are a process link:** an `albert-feedback` finding and the `docs/issues` bug filed from it (same repro, same fix commit 7eab3a15d). They score cosine 0.94 to 0.99. No agent files these twice by accident. Scores below leave them out (12 `same` of 106 pairs).

| Signal | Precision | Recall |
|---|---|---|
| Words rule (the B6 hint) | 0.17 (8 of 47 flags) | 0.67 |
| Title cosine >= 0.5 | 0.16 | 0.92 |
| Title cosine >= 0.8 | 0.50 | 0.25 |
| Title plus first 200 body characters, cosine >= 0.6 | 0.21 | 0.92 |
| Same, cosine >= 0.7 | 0.31 | 0.67 |

Area under the curve, `same` against the rest: title cosine 0.73, title plus body 0.85, body alone 0.75. The 20 controls are all `distinct`, and 23 of the 24 rule-only pairs are `distinct`: overlap is necessary and far from sufficient.

**Why titles fail:** the same subject recurs in different entries: gate tests, a proposal and the decision that adopts it, one tool with different defects. The real duplicates with low title overlap were found only through explicit links (title cosine 0.43 to 0.54, for example `box edit changes the body only` against `no box verb can discharge a frontmatter field`).

**Limits:** the pair sample is not random, so precision is optimistic against an add that compares one title with 20 to 90 peers. Round 2 chose 9 pairs by a `duplicate of` link in the body, so the body signal is partly circular for those pairs (the body names the other entry). Pair 43 is a low-confidence `same`. One labeller counted a second occurrence of a flaky test as `same` (pair 51), against the brief. The labels are model output, and the operator has not reviewed them.

**Round 3, the project model (CodeRankEmbed-Q4_K_M, the local llama-server at 127.0.0.1:48081, no prefix, as the repo's benchmark found best).** Same 122 pairs, scores without the 10 process links (12 `same` of 106):

| Text embedded | Area under the curve | Best precision at recall >= 0.66 | Best precision at recall >= 0.9 |
|---|---|---|---|
| MiniLM, title | 0.73 | 0.16 | 0.16 |
| CodeRankEmbed, title | 0.80 | 0.44 | 0.18 |
| CodeRankEmbed, title + 200 body characters | 0.89 | 0.67 (8 of 12 flags, threshold 0.78) | 0.23 |
| CodeRankEmbed, title + 800 body characters | 0.82 | 0.37 | 0.18 |
| CodeRankEmbed, title + 2000 body characters | 0.83 | 0.34 | 0.34 |

The project model beats MiniLM, and a short body helps most. A longer body does not help (the later text of a body, such as repro steps and logs, is probably shared by neighbours that are different problems; not tested). The thresholds are tuned on the same 12 positives, so they are a best case. The body signal stays partly circular (9 pairs were picked by a body link). At recall 0.9 about 3 of 4 flags are false. An add would need an embedding call for the new entry and the vectors of its peers, so the llama-server must run.

**Decision for the plan:** keep the words hint with its cap of 3 and no refusal. The strongest signal found is CodeRankEmbed on the title plus the first 200 body characters. Link a feedback finding to its issue by key.

**Round 4, held-out (thresholds fixed before labelling: 0.62 and 0.78 on CodeRankEmbed title + 200 body characters).** 77 pairs not used before, labelled by three Opus subagents from the bodies: 2 `same`, 11 `related`, 64 `distinct`. By stratum: 8 pairs at >= 0.78 gave 1 `same` and 3 `related`; 30 pairs in 0.62..0.78 (sampled from 423) gave 1 `same` and 6 `related`; 25 pairs in 0.45..0.62 (sampled from 39,547), 4 pairs that only the words rule flags and 10 controls were all `distinct`. So at >= 0.62 the precision for `same` is 2 of 38 (0.05), and 11 of 38 (0.29) for `same` or `related`. Round 3 reported 0.67 at 0.78: that was tuned in-sample on 12 positives and does not hold. The held-out pool is also harder than round 2: round 2 had taken the top 69 pairs, so the obvious duplicates were already used. The bodies of the `distinct` high scorers show the pattern again: different mutations of one review (pairs 60, 64), different leases of one pool (51), a proposal and the decision that adopts it (41, `related`).

**Decision for the plan (final for A3):** the words hint stays as built, capped at 3, with no refusal. No similarity threshold, word or embedding, refuses or auto-edits an add. The embedding signal finds neighbours that a reader of the new entry should open (29% `same` or `related` at >= 0.62), not duplicates (5%). If it is built, it is a `related` hint only and needs the llama-server at add time. Files: `a3v3_*` in the session scratchpad. Files: `a3v2_*.json` and `a3_*.py` in the session scratchpad, which a reboot clears; the pair list and labels belong in a `debug` box entry if the work continues.

**Index row:** | F-12 | 2026-11-23 | med | measurement | open | **Task A3 measured: title words and title embeddings do not separate duplicates from neighbours; the first 200 characters of the body help** |
