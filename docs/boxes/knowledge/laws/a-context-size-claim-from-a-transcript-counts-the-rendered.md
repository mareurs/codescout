---
kind: entry
status: in-force
title: A context-size claim from a transcript counts the rendered side, drops api-request-* rows and states its window
anchors:
- docs/PROBES.md sha256:7c9f7adeb7fc4b7a2c3a67fc34c365555869d1629c710b4788da79b3b3ddbf24
created: 2026-11-28
entry_kind: law
log:
- '2026-11-28 new created codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
- '2026-11-28 new confirmed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
- '2026-12-20 new -> in-force codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
- '2026-12-21 in-force confirmed codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
revisit_by: 2027-03-20
status_since: 2026-12-21
---

**A context-size claim from a transcript counts the `rendered` side, drops `api-request-*` rows and states its window.**
An attachment row stores its text twice: `attachment` holds it and `rendered` holds the model-visible form. Count `rendered`. Rows of type `api-request-blob` and `api-request-shape` are logging copies of the prompt, not model context: exclude them. Model-visible hook text is in attachment rows of `attachment.type == "hook_additional_context"`; a `hook_success` row keeps its text in `stdout` and usually has a null `rendered`. State the row window of the count, and count a session id once when it appears in several profile directories.

Reported by session 9e5f6732 (2026-11-26), which filed the friction (the transcript measured is not named there): an `invoked_skills` attachment read 191 KB and is 95 KB. A line-dedup found 94,750 redundant chars, and 1,372 once the `api-request-*` rows were excluded.

Source: friction `2026-11-26-transcript-size-counts-mislead-attachment-rows-store-their` in `quality/frictions`.

## Reaffirmed

2026-12-21: Checked docs/PROBES.md diff (c5667ae8a..bdc7f0414: sqlite3 ./ path, codescout index --verify, doctor/audit_log rows, llm-proxy reference move); transcript counting rules are unchanged.
