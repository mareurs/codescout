---
kind: entry
status: fixed-verified
title: 'box check (knowledge graph branch): ''Replaces: use 1 of [[x]]'' is read as a full supersession, and the remedy drops a link that still holds'
closed: 2026-12-24
created: 2026-12-24
entry_kind: friction
friction_kind: other
log:
- '2026-12-24 inbox created codescout:e02159a1-b687-4bb0-9246-557402b06a93'
- '2026-12-24 inbox -> fixed-verified codescout:cb384926-e0ac-4483-bc59-6cb4d7e05c58'
session: e02159a1-b687-4bb0-9246-557402b06a93
severity: med
status_since: 2026-12-24
tool: run_command
---

**Question for the knowledge graph branch, to answer before it is installed:** how does an entry say that it replaces only a part of another one?

**Seen** on `feat/knowledge-graph` (binary built at `7f9ec80ce`; `kg/ontology.rs`, where `replaces` is an alias of `supersedes`, is the same at `f716f435f`). The installed version does not read `Replaces` as a supersession, so existing entries use it with prose for a partial replacement.

**Reproduction**, three open entries of one collection:

```
big-design   Uses 1, 2 and 3.
new-design   **Replaces:** use 1 of [[big-design]]; uses 2 and 3 stay.
reader       **Rests on:** [[big-design]] (use 2)
```

- installed 0.15.0: `box check` reports nothing on them.
- branch: `[drift.stale_supersession_cite] reader (reader -> rests_on -> big-design -> superseded_by -> new-design)`, with the remedy `edit reader --unrel rests_on=big-design --rel rests_on=new-design`.

`big-design` is still open and nobody closed it as `superseded`. The remedy moves `reader` to an entry that does not hold what it rests on.

**Cost:** an agent that follows the printed remedy deletes a true dependency. Seen in one repository on 2 entries, where the replaced design was explicitly ruled not superseded.

**Options:** raise the finding only when the target itself has the status `superseded`; or treat `Replaces` as a supersession only when the line holds bare keys and no other text; or add a relation for a partial replacement (`amends`) and name it in the finding.

## Closed

Answered and fixed on feat/knowledge-graph in commit 27ad09970 (src/librarian/kg/ontology.rs, src/librarian/kg/hydrate.rs, src/librarian/kg/datalog.rs, docs/superpowers/specs/2026-12-24-knowledge-graph-design.md): (1) removed replaces from supersedes aliases (and --replaces shorthand) so prose '**Replaces:** use 1 of [[x]]' stays an untyped prose_cite; partial replacement uses prose + optional relates_to (or a collection-declared relations: amends shape); (2) check_stale_supersession_cites now fires drift.stale_supersession_cite only when the cited target itself has status superseded AND a live in-force successor head exists. Regression tests added in ontology::tests::replaces_prose_header_stays_untyped_prose_cite and datalog::tests::stale_supersession_cite_ignores_open_target_and_proposed_successor.
