---
kind: entry
status: live
title: 'Each file once and tests after the code: the expected code file in the top 5 for 14 of 18 questions against 12, and for 88 of 108 agent queries against 73'
created: 2026-12-29
entry_kind: measurement
log:
- '2026-12-29 live created codescout:9d32b747-bd08-499d-bcae-e26b0c74690c'
status_since: 2026-12-29
---

**Probe:** [[2026-12-28-does-search-by-description-find-a-document-as-well-as-a-code]] (gold set v1, 18 code and 18 document questions), 3 runs per build, 2026-12-29. Beside it a second set that is not in this repository, because its queries come from private projects: 137 queries that agents typed, 108 of them with an answer in code. Its expected files were read from the code without the search, and it was frozen before the first score.

**Builds:** base `d08b0550a`, new `8394b389d` (the same change is `2a5528362` in `experiments` after the rebase), both with `--features server-stack`, Qdrant hybrid, no reranker. The base figures come from the first build of the branch with the rules switched off.

| Set | Base | New |
|---|---|---|
| Set v1, code, in the first 5 | 12 of 18 | 14 of 18 |
| Set v1, code, documents off, in the first 10 | 14 of 18 | 16 of 18 |
| Set v1, documents, in the first 10 | 15 of 18 | 15 of 18 |
| Agent queries, code, in the first 5 | 73 of 108 | 88 of 108, none lost |
| Agent queries, code, first place | 40 of 108 | 52 of 108 |
| First 5 places that hold a repeated file or a test | 275 of 540 | 44 of 540 |

**Each rule alone** (agent queries, first 5 of 108; the choice rule was written before the scores): each file once 82; a test right after the file it tests 76; every test after the code 82; each file once and a test after its file 84; each file once and every test after the code 88, the one that is built.

**Read it so:**
- The expected files of the agent queries are never tests, so the set favours the rule on tests. A check from the other side: after 7 of 311 real searches that do not hold the word `test`, one of the next two calls opened a test.
- Paging: 4 pages of 5 against one page of 20, 42 queries, 840 places. Base: 12 repeated, 16 lost. An order over the whole list, instead of blocks of 20: 39 repeated, 57 lost (its base: 9 and 10). New: 15 repeated, 25 lost.
- Time: no clear difference. The load average was 59 to 77, so the figures (p50 156 ms and 178 ms) say little.

**Not measured:** a working reranker with the new order, the sqlite-vec store, the full gate.
