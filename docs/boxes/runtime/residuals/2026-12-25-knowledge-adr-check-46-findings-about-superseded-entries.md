---
kind: entry
status: done
title: 'knowledge/adr check: 46 findings about superseded entries became visible with e5fcf068e and are not repaired'
closed: 2026-12-25
created: 2026-12-25
entry_kind: residual
log:
- '2026-12-25 open created codescout:b892625b-8a92-4e23-915e-eaaea917e1f7'
- '2026-12-25 open -> done codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
status_since: 2026-12-25
---

**What is left:** `codescout box knowledge/adr check` reports 45 F8 (a document cites one of the 3 superseded entries) and one F1 (`2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a` is a proposal closed as `superseded`). Before e5fcf068e the script never saw a superseded entry.

**Do:** in a living document, point the citation at the successor. More than half of the 45 are in probe records and archives, which record what was read then: decide whether those paths join the evidence list of `docs/boxes/knowledge/adr/scripts/check.py`, instead of editing records.

**Done when:** the check prints no F8 for a record, and none for a living document.

## Closed

Resolved all 46 superseded-entry findings (plus 4 F9 findings) in `knowledge/adr check`:
- F1 (1): corrected proposal `2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a` from `superseded` to `adopted` with `**Adopted as:** [[2026-12-21-repo-memories-live-in-the-memories-box-with-agent-chosen]]` per `adr/readme.md`.
- Living drafts (2): repointed `docs/superpowers/plans/2026-09-27-taxonomy-append-recipes-test.md` and `docs/superpowers/specs/2026-09-27-taxonomy-append-recipes-test-design.md` to `2026-12-03-a-16-hex-artifact-id-citation-is-a-legacy-form-reported-at`.
- Records & `check.py` (remaining F8/F9): added `docs/boxes/quality/probes/files/`, `docs/issues/archive/`, and `docs/trackers/archive/` to `EVIDENCE_PREFIXES`; fixed `_scan_findings` so `NOT_CITATIONS` skips F8 as documented (not only F9) and added `scripts/audit-doc-refs-baseline.txt`, the E8-2 supersession plan, and the two closed historical bug records about ended ADRs; ignored `<!-- audit-doc-refs:ignore-refs` directives in F9.
Verified: `codescout box knowledge/adr check` reports 0 core findings, 0 F1, 0 F8, 0 F9 (only the 2 pre-existing unbuilt F2 decisions + 1 F10 note remain); `pytest docs/boxes/knowledge/adr/scripts/tests/` 111/111 passed.
