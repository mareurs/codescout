---
kind: entry
status: adopted
title: 'A box carries helper scripts that are not verbs: a readme directive points to a scripts folder with an index'
closed: 2026-11-25
created: 2026-11-24
entry_kind: idea
log:
- '2026-11-24 open created codescout:ce0a6936-5650-4ce2-bd20-10d01f955692'
- '2026-11-25 open -> adopted codescout:72b5fd28-6ef7-470e-a187-fd7e23bdd49d'
source: claude-plugins bug migration, 2026-11-24
status_since: 2026-11-25
---

**Claim:** a box can hold scripts that serve only that box and are not verbs. Its readme carries one directive line that points to a `scripts/` folder inside the box folder, and that folder has an index that lists each script with a one-line purpose, how to run it, and, for a temporary one, the event that ends it.

**What exists today:** a script in a box is a verb. It lives in `.codescout/scripts/<key>/<verb>.py`, runs as `codescout box <key> <verb>`, writes only through the door `codescout.doc.*`, and has a test in `.codescout/scripts/<key>/tests/` (`tests/test_box_verbs_have_tests.py` and `tests/test_box_verbs_write_only_through_the_door.py` enforce both). The name must not be a core name, and the first docstring line is the text of the open view. A script that is none of this has no home: it stays outside the box and is lost with the session.

**What is missing:**
- A place inside the box folder for a helper that is not a verb: a one-off migration, a converter, a check that reads many files, a generator of entries. Such a helper reads or writes files outside the door, and a test for each is more cost than the helper is worth.
- A way for the readme to say where the helpers are, so that an agent that opens the box (`codescout box <key>`) finds them without a search. One possible shape is a relation line in the readme, in the style of the lines that the idea about box to box edges proposes.
- An index file in that folder, so that the open view can list the helpers and the `check` step can find an index entry with no file, or a file with no index entry.
- A rule for the line between a verb and a helper. Unverified: a helper that a second box needs, or that an agent calls often, becomes a verb with a test.

**Source:** the bug migration of 2026-11-24 in the claude-plugins repository. Moving 18 bug files into the bugs box and repointing 29 path citations took three scripts (`migrate_issues.py`, `repoint_paths.py`, `seed_box_migration.py`). That repository has no `repoint` verb (its root card says `root scripts: none`), and the scripts lived in a scratchpad. The next box migration there must write them again.

**What would show it wrong:** if most helpers turn out to need the door and a test anyway, then a verb already fits and the gap is only a lighter template for a temporary verb. Check this against the existing verbs `measure` and `repoint` before building anything.

**Related (plain names, no relation line):** `a-skill-for-box-design-and-onboarding` asks whether a box needs a verb or an entry with a fenced script; `box-to-box-edges-are-relation-lines-in-the-readme` defines the readme line grammar; `a-box-template-is-a-readme-schema-and-a-list-of-verb-names` defines what a template ships.

## Now

2026-11-24: designed and approved in `docs/superpowers/specs/2026-11-24-box-memories-and-attachments-design.md` (approach A). A helper script is a file of an entry (`files/<entry-key>/`), and the entry that owns it is its index card; no separate index file. The plan follows.

## Closed

Built: spec docs/superpowers/specs/2026-11-24-box-memories-and-attachments-design.md, plan docs/superpowers/plans/2026-11-24-box-memories-and-attachments.md, ten tasks plus a final fix wave on experiments, last feature commit 32afcea9c. A helper script is a file of an entry (`files/<entry-key>/`, or `.hidden/<entry-key>/` for a local one) and runs with `codescout py <path>`. A script that the whole collection keeps and reruns lives in the `scripts/` folder of the collection, with one line in `scripts/index.md`; a script made for one entry stays a file of that entry (spec docs/superpowers/specs/2026-12-12-collection-scripts-index-design.md). Open items: bug 2026-11-25-the-ignore-check-of-a-committed-attach-counts-a-negated-rule.
