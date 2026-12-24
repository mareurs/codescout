---
kind: entry
status: done
title: 'repo-memories-p2: the stays group is not a move that the map code must follow'
closed: 2026-12-24
created: 2026-12-14
entry_kind: friction
log:
- '2026-12-14 open created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The plan (Task 4, last row; Review Focus) says the 6 `MEMORY_ROWS` topics and `onboarding` stay until `src/map/mod.rs`, `src/map/gather.rs` and the prompts change in the same commit. The scout found five facts that change that.
1. `MEMORY_ROWS` and `gather` are product code that every project runs. `gather` lists the file stems of `.codescout/memories`, so a project shows a row only for a topic file it has. `src/prompts/source.md:45` tells the agent of a new project to write `development-commands` and `gotchas` as topics; `src/config/project.rs:711` protects `gotchas` by default. A map row that names a box entry would be right for this repository and wrong for the others.
2. `gotchas` is a stub already: the text moved to the box `laws` on 2026-11-23 and the file lists its 19 keys. `onboarding` is 54 B and a flow writes it. Neither has anything to move.
3. `domain-glossary` (4.1 KB) and `project-overview` (2.6 KB) are under the 8 KB cap and have 5 and 7 reads in 30 days (`inventory.py 30`).
4. Only three topics are over the cap, and they are the most read: `architecture` 12,637 B (55 reads, 29 sessions), `development-commands` 11,612 B (47/23), `conventions` 13,265 B (42/22). One section of each is most of the excess: `development-commands` "The pre-commit gate" 7,246 B; `architecture` "Module Structure" 6,243 B; `conventions` "Environment-Agnostic Tuning" 4,335 B (the topic still holds 8,930 B without it, 738 B over the cap; "Testing Patterns" is 2,384 B).
5. `src/prompts/mod.rs:3855` reads `.codescout/memories` as an instruction surface for `instruction_surfaces_share_no_unlisted_passage`; a topic that leaves the directory leaves that test too.

**What I did:** Nothing in code or in the topics. I asked the operator to choose between trimming the three topics under 8 KB (no code), the full move of the plan (code in `src/map/`, `src/tools/onboarding.rs`, prompts), or leaving them, since `topic_cap_bytes = 8192` already stops growth.

**Worth keeping:** Before a plan moves a store that product code names, list which of those names are product behaviour for other projects and which are only this repository's use of it.

## Closed

Its rule is now this lesson, which every scout reads.

Evidence: [[2026-12-24-product-code-a-rule-of-this-repository-is-not-a-rule-of]]
