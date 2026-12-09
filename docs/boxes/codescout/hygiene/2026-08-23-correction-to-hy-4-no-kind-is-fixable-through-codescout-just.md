---
kind: entry
status: open
title: Correction to HY-4 — "no `kind:`" IS fixable through codescout, just not through `artifact(update)`
created: 2026-08-23
entry_kind: meta
status_since: 2026-08-23
---

## HY-16 — Correction to HY-4 — "no `kind:`" IS fixable through codescout, just not through `artifact(update)`

**Valid:** dated 2026-08-23

**Type:** correction · **Observed:** 2026-08-23, this sweep.

[[codescout-hygiene:HY-4]] stated the "no `kind:`" D4 sub-class "cannot be fixed through the librarian at all." That
was true of `artifact(update)` specifically (`kind` is not in its accepted patch-key list) but
not of codescout as a whole. Tested directly on `docs/trackers/archive/index-scope-default-ignores.md`
(then applied to 21 more): `edit_markdown(path=..., frontmatter={set:{"kind":"tracker"}})`
succeeds with no `heading`/`action` required — frontmatter-only mutation is a supported call
shape the tool schema's own field descriptions don't make obvious — followed by
`librarian(action="reindex")`, which picks up the new `kind:` and reclassifies the row. All 22
files confirmed reclassified via a follow-up `artifact(find, filter={"rel_path":...})`.

**Why this worked where `artifact(update)` can't:** these files are unguarded — no
augmentation, no stamped `id:`, no `entry_prefix`. `librarian_guard` only blocks direct
markdown edits on files that are catalogued *and* augmented/stamped/a declared ledger; a
plain `kind: unknown` tracker with none of those is directly editable. The fix is one call
class narrower than [[codescout-hygiene:HY-4]] implied, not absent.

**Kin:** [[codescout-hygiene:HY-4]] (the claim being corrected).
