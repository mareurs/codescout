---
kind: entry
status: inbox
title: Reserving revisit_when broke an existing collection that declared it as its own field; the only sign was a 'not searched' line in other answers
created: 2026-12-18
entry_kind: friction
friction_kind: other
log:
- '2026-12-18 inbox created codescout:9d56d5a3-7ff3-49d2-aed8-b677b149a1e1'
session: 9d56d5a3-7ff3-49d2-aed8-b677b149a1e1
severity: low
status_since: 2026-12-18
tool: codescout box
---

Reproduction: a collection readme (made from a repository-local template) declares `fields: revisit_when: {type: scalar}`, and one adopted entry holds `revisit_when: <text>`. After the build that made `revisit_when` a built-in field (2026-12-18), the whole collection fails to load: "field name \"revisit_when\" is reserved (a table column or a frontmatter key no write can set); give the field another name". `box find` and the start-of-session views only say "not searched: <collection>: ..." in a trailing line, and `box new` lists the template as broken; no answer says that a release caused it, and nothing checked the repositories that use the box before the name was reserved. Fix taken here: rename the local field (the built-in cannot replace it, since it is taken only by a blocked or deferred status). Expected: a reserved-name change ships with a check (or `codescout box check` finding) that lists every collection declaring the name, and a collection that fails for this reason is named in `codescout box` itself, not only in a trailing line of other verbs.
