---
kind: entry
status: adopted
title: A concept-shaped grep gets search_by_description results attached, and says so
closed: 2026-12-28
created: 2026-12-06
entry_kind: idea
log:
- '2026-12-06 open created codescout:e3a26c2d-0ae0-44fb-8117-42e084102d9f'
- '2026-12-28 open -> adopted codescout:943dc9ff-948c-463a-98de-8b5947a7b15b'
source: operator, 2026-12-06, after the Harbor smoke
status_since: 2026-12-28
when: next
---

**Idea:** When an agent's grep is a "hail mary" (it searches for a concept, not a known string), codescout runs `search_by_description` with the same words and attaches the top results to the grep answer, with one line that says it did so. The agent gets the semantic hits without having to choose the tool.

**What exists today (checked 2026-12-06):**
- The companion's `hooks/core/pre-tool.mjs` prints advice on a native `Grep` or a shell `grep`, and the advice lists `search_by_description(query=...)`. It is text only; no search runs.
- codescout's `grep` (`src/tools/grep.rs`) answers a bare `0 matches` when the zero is trustworthy (ADR [[2026-11-23-a-negative-result-names-the-scope-it-examined-and-stays]]).
- `docs/superpowers/specs/2026-03-25-query-shape-detection-design.md` detects regex-shaped input to the symbol and pattern tools; it does not detect concept-shaped input.

**What is missing:**
- A detector for a concept-shaped search. Candidate signals, none measured yet: an alternation of plain words (`route|forward|resume`), `-i` with several plain words, a zero-hit or huge-hit result, several greps in a row on related words.
- The attachment: the top 3 to 5 `search_by_description` hits, after the grep result, under one line such as "grep found N lines; this looks like a concept search, so here are the semantic matches too".
- Two delivery paths: codescout's own `grep` tool, and a companion hook on the native `Grep` and on `Bash` grep. In the Harbor smoke the agent used only Bash `grep` and `sed`, so only the hook path would have reached it.

**Rests on:** [[2026-12-06-harbor-smoke-on-swe-rebench-07-2026-the-code-intel-arm-runs]] (0 codescout calls with all 7 tools loaded).

**Experiment that judges it:** on Harbor tasks, replay the greps of recorded trajectories through the detector, and count how often the detector fires and how often the gold-patch files are in the attached hits but not in the grep hits. Then run an arm with the attachment on against the code-intel arm without it. Blind spot: a replay does not show whether the agent reads the attached hits.

**Cost:** each attached search adds an embedding call and about 1 to 2 KB to the answer. A false detection adds noise to a precise grep, which costs tokens and trust. It needs an index, which a new project does not have.

## Now

Spec docs/superpowers/specs/2026-12-07-concept-grep-search-design.md is implemented (Tasks 1-9; the probe has simulate and live modes). Open follow-ups: retire the other concept advice (the prompt and hook text the attachment replaces), and the Harbor plugins arm A/B that tests whether the attachment changes an agent's next opens.

## Closed

Built.

**Promoted to:** [[2026-12-07-concept-grep-search-design]] (status Implemented)

What is left is filed in `runtime/residuals`: "Concept grep: retire the older concept advice, and test the attachment with the Harbor plugins arm".
