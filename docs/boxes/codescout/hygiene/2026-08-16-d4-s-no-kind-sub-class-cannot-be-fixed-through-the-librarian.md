---
kind: entry
status: done
title: D4's "no `kind:`" sub-class cannot be fixed through the librarian at all
closed: 2026-12-25
created: 2026-08-16
entry_kind: meta
log:
- '2026-12-25 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-25
---

## HY-4 — D4's "no `kind:`" sub-class cannot be fixed through the librarian at all

**Kind:** miss · **Sweep:** 2026-08-16 · **Status:** open — the misleading half is fixed,
the gap is not

D4's proposed fix is "reconcile via `artifact(update)`". For the `status`/`title` half that
works — updating a frontmatter-less file synthesizes a block. For `kind:` it does not:
`patch` does not accept `kind`, `extra` explicitly rejects it as schema-modelled, and the
rejection's hint ("pass `kind=` as its own parameter instead") names a parameter `update`
does not read — following it returns `missing field 'patch'`.

So nine files this sweep end with a catalog row saying `kind: tracker` and a file that does
not declare it. Any consumer reading the file rather than the catalog — a fresh clone's
reindex, a non-librarian reader — sees an unclassified document.

Filed as `docs/issues/archive/2026-08-16-artifact-update-kind-hint-misroutes.md`, fixed on
`experiments` in `99fa967f` — but only the *misleading* half. The hint now names remedies
that exist on the surface that refused: on `update` it says `kind` is fixed once the
artifact exists and `patch` does not accept it, instead of pointing at a parameter that
is not there. Scouting the fix widened the finding — `update` has no top-level
reserved-key parameters at all, so the old hint misrouted `status`, `title`, `owners`,
`tags`, `topic` and `time_scope` too, not only `kind`.

**The gap itself stands: there is still no way to write `kind:` into a file's frontmatter
through the librarian**, so D4's proposed-fix column remains wrong for this sub-class and
the skill should still say so rather than have each sweep rediscover it. What changed is
that a sweep now learns that from the error instead of from a wasted round-trip. Closing
the gap for real is the filed option 2 — accept `kind` in `patch`, re-classifying the
catalog row atomically — deliberately not taken, because reclassification side effects
need thought and are not required to stop the misrouting.

## Closed

D4 no longer proposes the refused edit when the catalog row holds the right kind

Evidence: ../claude-plugins/codescout-companion/skills/tracker-hygiene/SKILL.md:87
