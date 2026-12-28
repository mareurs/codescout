---
kind: entry
status: live
title: Does search_by_description find a document as well as a code file? (code gold set v1 and document gold set 1, 18 questions each)
created: 2026-12-28
entry_kind: probe
log:
- '2026-12-28 live created codescout:94e6d114-8ee7-4af0-a967-dea0f4bd389e'
source: compare.py
status_since: 2026-12-28
topics:
- semantic-search
---

**Measures:** For two or more builds of `codescout`, over repeated runs: how many questions have an expected file in the top 5 and the top 10 of `search_by_description`, on the code questions of gold set v1 (documents on and off) and on 18 new questions that one Markdown file answers each. It also reports whether identical calls return an identical order, latency, and the size of the answer.

**Does not check:** The quality of the returned snippet. Ranks beyond 10. A second document that also answers the question: only the one named file counts, so a miss can still be a useful answer.

**Fixed before the first run:** The 18 document questions were written from the file tree and from the text of the files, by one author, without a search. They avoid the words of the title. The author knew the change that they would judge.

**Run:** `python3 compare.py <gold.json of v1> gold-docs.json --bin old=<binary> --bin new=<binary> --repo <checkout with an index>`. `run.py` must lie beside `gold.json`: the script reuses its MCP client. It reads the indexes and writes nothing but `--out`.
