---
kind: entry
status: duplicate
title: doc(move) leaves the relative links of the moved file broken and rewrites no relative citation
closed: 2026-12-18
created: 2026-12-17
entry_kind: friction
log:
- '2026-12-17 inbox created codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
- '2026-12-18 inbox -> duplicate codescout:ed4fc7b4-ee55-4681-b51b-c8fc01684e32'
severity: low
status_since: 2026-12-18
---

**What happened:** `doc(move)` of a flat tracker from `docs/trackers/` to `docs/research/` mints a new id and rewrites key citations only (`key_citations_rewritten: []` in every move). It does not rewrite the relative markdown links inside the moved file, and it does not rewrite relative or path citations in other files. It only lists them in `inbound_path_citations`.

**Evidence:** the first moved file, `docs/research/2026-09-18-typesafe-jev-report-feedback.md`, had 11 links that no longer resolved, for example `(local-semantic-evaluator-design.md)` and `(archive/retrieval-benchmark.md)`. I found them only after the commit. Commit `81c910ab7` repairs them. The pre-commit hook "warn when a moved path is still cited" passed and did not see them.

**Cost:** a helper script (`mv.py`, attached to the design lesson of this box) that rewrites inbound citations in three spellings (full path, relative path, id) and the outbound links. Without it, each move needs the operator to repair links by hand.

**Wanted:** one move verb that does the whole job and checks that every relative link of the moved file and of each citing file still resolves.

**Promoted from:** [[2026-11-25-doc-move-leaves-the-relative-links-of-the-moved-file-broken]]

## Closed

Defect filed as quality/bugs 2026-12-18-doc-move-leaves-the-relative-links-of-the-moved-file-and-of; the bug tracks the fix and its re-measure.
