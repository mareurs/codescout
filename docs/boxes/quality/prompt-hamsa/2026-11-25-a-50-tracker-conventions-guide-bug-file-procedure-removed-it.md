---
kind: entry
status: partial
title: 'A-50: tracker-conventions guide: bug-file procedure removed, it is one repo''s pattern'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 partial created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-50
**Date:** 2026-11-11
**Artifact:** `src/prompts/guides/tracker-conventions.md`: its bug-file sections (seven) and the bug query, plus the routing of `docs/issues/` paths to it
**Gap:** After [[2026-11-25-a-49-tracker-conventions-guide-a-direct-get-guide-overflowed:A-49]] the guide still described one repo's bug-file pattern (directory, frontmatter, status vocabulary, claim call, triggers, fix provenance, archive timing). Every session that fetches the guide reads it, including a session with no bug in front of it, and another repo keeps bugs elsewhere or in another shape. Most of it was already in `docs/issues/_TEMPLATE.md`
**Move:** Delete the seven bug-file sections and the bug query: 21,928 B to 16,545 B. Move what the template lacked into it (the `## Fix provenance` block, the claim release call, a pointer to the generic sweep rules). Stop routing `docs/issues/` paths to the guide. Doctor findings cite the template. A test fails if the guide names a repo-specific artifact kind. Removed text kept verbatim in the derivations doc
**Prediction:** Sessions that close or claim a bug still write a valid `## Fix provenance` record, because the template they copy states it and the doctor advisory states the shape inline. The share of `fixed`/`mitigated` closings with no anchor stays at or below its 2026-10-17 to 2026-11-03 level (95 of 165)
**Confidence:** low (N=0)
**Outcome:** Gate green: 6,412 and 9,316 nextest tests, 1,827 Python tests, clippy --features local-embed after an unrelated lock bump. Live: direct fetch inline at 16,545 B; a bug find ships nothing from the guide; tracker routing not checked live. Behaviour unmeasured (N=0)

## A-50 — tracker-conventions guide: bug-file procedure removed, it is one repo's pattern

**Valid:** dated 2026-11-11

**Status:** shipped; live-checked in part (2026-11-11, rebuilt server). A direct `get_guide("tracker-conventions")` returned the full 16,545 B inline with no issue path in it. A bug `find` shipped only `librarian` § Filter Syntax and nothing from this guide. The tracker side was NOT checked live: a tracker `get` overflowed to the progressive-disclosure guide, and a tracker `find` shipped nothing because this session already held the whole guide; the server tests cover it. The behaviour claim is UNVERIFIED (N=0).

**Symptom:** none observed in a failing run. The user read the 21,928 B guide after [[2026-11-25-a-49-tracker-conventions-guide-a-direct-get-guide-overflowed:A-49]] and ruled that documentation for issues belongs in `docs/issues/_TEMPLATE.md` only, because other repos use other patterns and a session with no interest in issues should not be shown them.

**Read-as-stranger gap:** the guide named `docs/issues/`, `kind: bug`, `experiments` as the fix-SHA label, a claim call and a trigger list. None of it applies outside this repo, and most of it was already in the template.

**Decoration cut:** seven sections (Bug files, Bug frontmatter and status vocabulary, Claiming and releasing a bug, The unverified caveat, Settled caveats, Trigger rules, Closing a bug) and the bug `find` query with its zombie note. P-4 burden: each deleted rule either had a copy in the template or moved there. New to the template: the `## Fix provenance` block (SHA, patch-id, plural, other repository, fenced quotation, `no_fix_commit`, merge commits), the claim release call, and the pointer to `get_guide("tracker-conventions")` § *Archive — re-point the citations*. The verbatim text is in `docs/conventions/tracker-conventions-derivations.md` § *Moved out: the bug-file procedure*.

**Contract moved:** `names_tracker_path` matches `docs/trackers/` only, so a bug path and a bug move route to `librarian`. Three doctor findings name the repo's bug template instead of a guide heading. The fix-anchor token test now reads the template. The archive headings are `Archive — …`, and `librarian.md` cites the unique prefix `§ *Archive — stage*`. The per-call share test relaxed from a quarter to half of the guide, by decision of the user, because the guide is 15 KB and `append_entry` still delivers 5.4 KB. The worst-case move budget fell from 13,886 B to 7,188 B, because it now archives a tracker.

**Eval status:** behaviour absent (N=0 graded examples). Structure present: tests pin the routing, the sections, the template's tokens and the rule.

**Limit:** a bug file's move no longer injects the sweep sections. The template points at them, so an agent reaches them only if it follows the pointer. That is the cost of the user's choice.

**Recommended next move:** measure the prediction. Count `terminal_status_without_fix_anchor` findings among bugs closed in the 14 days after this ships against the 14 days before. A rise falsifies the claim that the template carries the shape as well as the guide did, and restores the case for a short product-level pointer.

**Prediction:** closings keep a valid `## Fix provenance` record at the same rate or better.

**Confidence:** low. The baseline is the doctor's own figure (95 of 165 closings with no anchor, 2026-10-17 to 2026-11-03), not a graded run.
