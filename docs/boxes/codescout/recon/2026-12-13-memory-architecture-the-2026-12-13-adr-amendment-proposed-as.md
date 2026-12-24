---
kind: entry
status: done
title: 'memory-architecture: the 2026-12-13 ADR amendment proposed as P1 an index that src/map already renders, and said topics have no date'
closed: 2026-12-24
created: 2026-12-13
entry_kind: friction
log:
- '2026-12-13 open created codescout:e675389b-a59d-4cfa-ad5c-0a1c2e5c43c1'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** The amendment of 2026-12-13 to [[2026-11-23-repo-memories-live-in-boxes-only-with-an-entry-cap-a]] (`68d1c7a61`) proposed P1, "a described index, rendered once by the binary, with a byte budget", as work to start. The code already holds it: `src/map/mod.rs` (`render`, `MAP_BUDGET` 500 characters, `MAP_MAX_ROWS` 8) renders the project map into the server instructions since 2026-12-01, by the spec `docs/superpowers/specs/2026-12-01-onboarding-generated-map-design.md`. The same amendment said a topic has no date; `src/memory/metadata.rs` (`5e2766cef`, 2026-11-27) prints `Record metadata: created=… · updated=…` on a topic read. Both claims were written and committed before `codescout box recon lessons` was run, against the lesson [[2026-12-13-session-start-run-codescout-box-recon-lessons-before-the]]. The operator answered "go" to P1 on the wrong premise.

**What I did:** Corrected the date claim in `540723532`. Scouted P1 before any code: what is left of it is (a) the SessionStart hook line `codescout MEMORIES:` (`claude-plugins/codescout-companion/hooks/session-start.mjs:244`), a second list from the JS reader of `detect.mjs`, and (b) `memory(action="list")`, which prints bare names although 69 of 73 topics start with an H1 title (4,646 characters in all). Rewrote P1 in the amendment to say this, and put the smaller choice to the operator.

**Worth keeping:** the lesson above already says it; this is its second miss on the day it was filed. An amendment that says "X is missing" gets a search for the behaviour (here: "rendered", "map", "index" under `src/`) before the first commit.

## Closed

Its rule is now this lesson, which every scout reads.

Evidence: [[2026-12-24-before-you-write-that-codescout-lacks-something-search-for]]
