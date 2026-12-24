---
kind: entry
status: done
title: 'repo-memories-p2: Task 5 puts a rule of this repo into product code that every project runs'
closed: 2026-12-24
created: 2026-12-14
entry_kind: friction
log:
- '2026-12-14 open created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The plan (Task 5) says: refuse a write of a shared topic over 8 KB and name `knowledge/reference`. The scout found five facts.
1. `knowledge/reference` is a box of this repo. `grep` over `src/*.rs` finds it only in two comments (`src/server.rs:509`, `src/tools/core/types.rs:890`). A refusal in product code that names it would send an agent in another repository to a box that does not exist there.
2. The refusal belongs in `src/memory/guarded.rs`, which every project runs. The onboarding text (`src/prompts/source.md:45`) tells the agent of a new project to write `development-commands` and `gotchas` as topics, so topics are the only store there.
3. Three of the seven kept topics are over 8,192 B today: `conventions` 13,265, `architecture` 12,637, `development-commands` 11,612. A rule "refuse over 8 KB" would refuse even a write that shrinks them.
4. Three writers do not meet the shrink guard in the same way: `write_onboarding_memories` (`src/tools/onboarding.rs:1233-1262`) calls `store.write` and so skips `guarded.rs`; `guarded_section_write` (verbs `add`, `edit`, `drop`) has no shrink guard and can grow a topic; the dashboard calls `guarded_write`.
5. `.codescout/usage.db` (from 2026-11-14): 7 shared topic writes over 8,192 B, the last on 2026-11-19, all to topics that moved since (`research/*`, `*-state`). The seven kept topics got 8 successful changes in the same span, all small.

**What I did:** Nothing in code. I asked the operator which rule Task 5 should state: off by default and set per project in `[memory]` of `.codescout/project.toml`, on for every project, or dropped.

**Worth keeping:** A rule that an ADR decided for this repo's memory becomes product code for every repository. Before a plan names a target in a refusal, check that the target exists in the product and not only here.

## Closed

Its rule is now this lesson, which every scout reads.

Evidence: [[2026-12-24-product-code-a-rule-of-this-repository-is-not-a-rule-of]]
