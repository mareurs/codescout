---
kind: entry
status: inbox
title: search_by_description with documents included (the default) puts the expected code file in the top 5 for 6 of 18 gold questions, against 11 to 12 with include_docs=false
created: 2026-12-28
entry_kind: friction
friction_kind: other
log:
- '2026-12-28 inbox created codescout:9d32b747-bd08-499d-bcae-e26b0c74690c'
session: 9d32b747-bd08-499d-bcae-e26b0c74690c
severity: low
status_since: 2026-12-28
tool: search_by_description
---

Measured 2026-12-29, build 6bff2da3e, gold set v1 (measures/semantic-search 2026-12-14-does-search-by-description-put-an-expected-file-in-the-top-5), 3 runs per setting, only `include_docs` changed.

- `include_docs=false`: 12, 12, 11 of 18. The baseline of 2026-12-14 was 11.
- default: 6, 6, 6 of 18. Markdown fills 50 of the 90 top-5 places. In the codescout workspace: 1 of 6 against 4 to 5.

The gold set and its baseline use `include_docs=false`, so the setting that most calls use was never measured. In the usage databases of two repositories since 2026-12-15, 397 of 487 calls leave `include_docs` at the default (automated runs included).

Limit: the gold set accepts only code files. A document in the top 5 can still answer the question; that was not graded.
