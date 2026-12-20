---
kind: entry
status: in-force
title: A context-size claim from a transcript counts the rendered side, drops api-request-* rows and states its window
anchors:
- docs/PROBES.md sha256:62fe3032ece8fc467594c49533a2fbbb61f38e80ad69f91eadae7c3af68bf52a
created: 2026-11-28
entry_kind: law
log:
- '2026-11-28 new created codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
- '2026-11-28 new confirmed codescout:2fafbbf1-9bcd-438a-81f9-de0c81cbbb46'
- '2026-12-20 new -> in-force codescout:986e20a8-71f3-4d22-b814-26b1e187157d'
revisit_by: 2027-03-20
status_since: 2026-12-20
---

**A context-size claim from a transcript counts the `rendered` side, drops `api-request-*` rows and states its window.**
An attachment row stores its text twice: `attachment` holds it and `rendered` holds the model-visible form. Count `rendered`. Rows of type `api-request-blob` and `api-request-shape` are logging copies of the prompt, not model context: exclude them. Model-visible hook text is in attachment rows of `attachment.type == "hook_additional_context"`; a `hook_success` row keeps its text in `stdout` and usually has a null `rendered`. State the row window of the count, and count a session id once when it appears in several profile directories.

Reported by session 9e5f6732 (2026-11-26), which filed the friction (the transcript measured is not named there): an `invoked_skills` attachment read 191 KB and is 95 KB. A line-dedup found 94,750 redundant chars, and 1,372 once the `api-request-*` rows were excluded.

Source: friction `2026-11-26-transcript-size-counts-mislead-attachment-rows-store-their` in `quality/frictions`.
