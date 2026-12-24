---
kind: entry
status: done
title: 'context-engineering: git log -S on the removed untrusted-content topic kept the fence idea from re-proposing an evaluated, removed rule'
closed: 2026-12-24
created: 2026-12-13
entry_kind: win
log:
- '2026-12-13 open created codescout:38ed83f7-5955-40ee-8f5d-796e0e9241e6'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the pattern [[2026-12-13-text-that-someone-else-wrote-comes-back-inside-a-tag-the]] was about to become a horizon idea, "mark text that others wrote". `git log -S'"untrusted-content"'` found the rule's whole life: shipped in `893d9b0d5` (2026-07-03) after eval A-5, reviewed in `docs/research/2026-07-03-untrusted-content-rule-threat-model-brief.md` (operator scope: reliability, not injection; "the marker was never a boundary"), left pull-only with no trigger (A-30), out of the guide list in `8e6877a53` (2026-11-25).

**What I did:** wrote [[2026-12-13-text-another-writer-wrote-reaches-the-agent-inside-a-fence]] from that history: a per-answer fence name is the answer to "a static marker is forgeable", the surface list A-30 asked for is the first missing item, and an A-5-shaped eval comes before any build.

**Without it:** the idea would have proposed a static marker that the July review had already judged no boundary, ignored the operator's reliability scope, and repeated A-5's eval design from nothing. The test `untrusted_content_is_gone` (`src/tools/guide.rs:240`) would have read as "never tried", not as "tried and removed".

**Worth keeping:** before promoting a pattern that codescout "lacks", search the history of the nearest removed thing (`git log -S` on its name or its test), not only the current tree.

## Closed

A general habit that names nothing of this repository. Search history of a removed thing (git log -S) before proposing it again.
