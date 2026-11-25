---
kind: entry
status: open
title: 'Box templates lenient: review findings deferred at the merge (Minor 1, 3, 4, 5)'
created: 2026-11-24
entry_kind: residual
log:
- '2026-11-24 open created codescout:b93b94fc-25c1-47de-aa74-0d437673c264'
- '2026-11-25 edited:topics codescout:b93b94fc-25c1-47de-aa74-0d437673c264'
status_since: 2026-11-24
topics:
- box-templates
---

Merged 1bf0ebde9 (branch feat/box-templates-lenient-20261124, tip 12e717a41) on the user's word, before the gate finished. Opus review: approved; the one Important (the readme-less reason did not name its folder) and Minor 2 (the way out) are fixed in 12e717a41. Left open:

- Minor 1: a failed implicit bare-name read (`box new docs k` with a `docs/readme.md` that is no template) prints only the bundle's reason; the template list and the old-folder pointer are lost. Append both when the read was implicit.
- Minor 3: a readme-less folder in `.codescout/box/templates/<name>/` blocks a bundle of the same name given by path, and the clash text says "a template named <name>" although it is none.
- Minor 4: a link out of the repository is read silently under a bare name; the note could name the target folder when it differs.
- Minor 5: `by_path` prints `{given}` raw in "the bundle {given} is broken"; a control character in a link name reaches the terminal (older bug, now reachable from a bare name).

Not done: the gate result on the branch tip (job ran in the worktree); re-run `./scripts/gate.sh` there if the output is lost. Operator steps stay as in the handoff entry.
