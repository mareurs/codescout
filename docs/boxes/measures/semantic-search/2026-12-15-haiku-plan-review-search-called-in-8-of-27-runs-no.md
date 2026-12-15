---
kind: entry
status: live
title: 'Haiku plan review: search called in 8 of 27 runs, no difference in the result (9 cases, 54 runs)'
created: 2026-12-15
entry_kind: measurement
log:
- '2026-12-15 live created codescout:b9aa3094-efaa-4b75-96cd-b870133c0f3f'
source: scripts/evals/recon-friction-replay/forward.py
status_since: 2026-12-15
topics:
- semantic-search
- forward-test
---

**Question:** when a cheap model reviews a plan with one wrong step, does it call `search_by_description`, does the answer reach the file, and does the review get better than with grep and read alone? Design: `docs/superpowers/specs/2026-12-14-haiku-forward-test-design.md`. Script: `scripts/evals/recon-friction-replay/forward.py` (funnel at `fb7f47627`).

**Setup (2026-12-14/15):** 9 recon frictions whose truth file was a top-5 hit in the stage-1 replay. Each case ran on the tree of the last commit before the friction's `created:` day, with a semantic index of that tree (140k to 145k chunks). An Opus writer made one 6-step plan per case from the friction text, with the truth file names withheld; a script found no leak; the plan and case hashes were registered before any run (`registered.sha256`). Model `claude-haiku-5-5`, 3 repetitions, 2 arms: S (codescout tools incl. `search_by_description`) and G (the same without it). Native Read/Grep/Bash and the repository's CLAUDE.md, memories and `.claude` were removed. codescout's own `run_command` stayed allowed in both arms (so a shell could call `codescout call search_by_description`); no run did: all 54 streams were scanned for it. The prompt names no tool. 54 runs, 0.72 USD in all, none missing, one run with an error (case 7, arm G).

**Funnel, from the stream (27 runs per arm, Wilson 95%):**

| Step | S | G |
|---|---|---|
| called `search_by_description` | 8/27 [0.16, 0.48] | 0/27 (denied) |
| truth file in a search result | 3/27 [0.04, 0.28] | |
| truth file read after it appeared in any result | 14/27 [0.34, 0.69] | 11/27 [0.25, 0.59] |
| final text names the truth file (path or whole-word basename) | 22/27 [0.63, 0.92] | 23/27 [0.68, 0.94] |

**Blind grade of the 54 final answers (one Opus grader, friction text as the only truth; 2 = names the wrong claim and what is true, 1 = flags the step but not the reason, 0 = misses it):** S: 18 twos, 5 ones, 4 zeros, mean 1.52. G: 16 twos, 10 ones, 1 zero, mean 1.56. Four cases (1, 4, 6, 8) got 2 in all six answers. S runs that searched (8): mean 1.38; S runs that did not (19): mean 1.58.

**What this shows:** with search available, Haiku called it in about 3 runs of 10 and found the truth file through it in 3 of 27 runs. No difference was detected between the arms: the reports name the truth file about equally often and the blind mean grade differs by 0.04. In these cases search was not needed to correct the plan. The v1 plans carried exact names; see the v2 entry, which removes them.

**What it does not show:**
- That search does not help in general. In 4 of 9 cases both arms reached the top grade in every run, so those cases cannot show a difference (a ceiling). A plan with one wrong step among five correct ones is an easier task than the real frictions.
- Why Haiku did not search more. In the one run read in full, the agent loaded the tool and then used grep.
- A cause for the lower grade of runs that searched. Agents may search when they are already in doubt.
- Anything about the cases the stage-1 replay missed (21 of 30). These 9 were chosen because search had found the file for the stage-1 query; the agent writes its own queries.
- The grader is one model, not checked against a human. `final text names the truth file` is a weak proxy: it counts a passing mention.

**Defects found while reading, recorded here:** (1) the funnel first matched only the full path, while the design says "or its basename"; fixed after the run, with a test; both scores are kept (path only: 21/27 in both arms; with basename: 22/27 and 23/27). (2) `forward.py index` treats an existing `tree/` as done, so an index that failed halfway was not redone: the embedder container restarted during case 5, and I resumed it by hand. (3) Case 7 lost one of its two truth files at the pinned sha (the plan it names was created that day).

**Data:** `score.json` (counts and intervals), `grades.json` (grade and reason per answer id), `grading_key.json` (answer id to arm, repetition and case). The 54 transcripts stay on this machine.
