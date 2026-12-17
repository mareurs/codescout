---
kind: entry
status: done
title: '`trackers apply` leaves a sidecar the source does not declare, and the skill does not say so'
closed: 2026-12-17
created: 2026-11-23
entry_kind: friction
log:
- '2026-11-23 open created codescout:aac04bfc-277b-441d-9a77-fb82cd05d632'
- '2026-12-17 open -> done codescout:post-release-d16'
status_since: 2026-12-17
---

**What happened (measured 2026-11-23 on the skill's own fixture):** after `apply`, `docs/augmentations/docs-trackers-demo-log.yaml` is still in the tree. The source `docs/trackers/demo-log.md` has no `expects_augmentation:` line, so `apply` does not retire the sidecar (codescout `970827aa6`; background in [[2026-11-22-rel-path-for-is-not-injective-so-two-documents-can-share-one]]).

**Not known:** whether `inventory` now omits `.sidecar` for such a source. The title of `8d0deb18b` says it reports a sidecar only when the source declares it, but I did not run it. If it does omit it, the skill's Step 8 line "Sidecar: its path and the proposed fate" shows nothing, and the user is never told that an orphan stays behind.

**Expected:** a tracker whose sidecar is known only by its derived name is told before `apply` that the sidecar will stay, and why.

**Also open, deferred on purpose (the rule moved twice in two days):** the fixture should declare its sidecar. One extra frontmatter line shifts every line number, and the worked example in `references/mapping.md` pins lines 6, 7, 11 and 37. With the line added and the mapping unchanged, `apply` refuses with 10 errors. The fix is the fixture plus the renumbered example. Skill files are not live until a claude-plugins release.

**To see it:** build the fixture with `tests/lib/tracker-migration-fixture.sh <dir>` (claude-plugins), place the example mapping from `mapping.md`, run `codescout trackers apply <mapping> --project <dir> --no-old-catalog --json`, then `ls <dir>/docs/augmentations`.

## Closed

Fixed in claude-plugins `64234e50` (the fixture declares its sidecar). `references/mapping.md` states the rule: inventory shows a sidecar only when the source declares it. A per-source warning from the tool stays optional. Checked 2026-12-17.
