---
kind: entry
status: done
title: 'prompt-engineering-graph: the seed''s done-condition cannot hold, and iron-laws-detail reaches no agent'
closed: 2026-12-24
created: 2026-12-13
entry_kind: friction
log:
- '2026-12-13 open created codescout:475155e2-5664-42bc-ae5e-c201e7800a13'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** the spec's § Seed says the three opening-guide variants "share at least the ALWAYS VERIFY rule", so one feature is `part_of` three surfaces, and it seeds `iron-laws-detail.md` as a second provider of the Iron Laws. The code says otherwise. `project-activation-bootstrap-reminder.md` is one segment, `bootstrap-reminder`, with no ALWAYS VERIFY line: it shares the memory step and the recon rule with the full guide. The three variants are one context-map entry (`2026-12-13-a-session-reads-the-text-of-its-opening-guide-whole-short-or`, three anchors), so a fragment of any variant is `part_of` that one entry. `iron-laws-detail.md` is not in `topic_body` (`src/prompts/mod.rs:787`), `get_guide` refuses it as internal (`src/tools/guide.rs:222`), and only tests include it: no agent reads it, and no context-map entry anchors it.

**What I did:** the plan drops `iron-laws-detail` from the seed (a fragment of it would claim a `Part of` that no agent sees), seeds `server_instructions` and the three opening variants, and restates the done-condition so it holds on the real text: ALWAYS VERIFY has two providers (full and subagent variant), the memory step and the recon rule have two (full and reminder).

**Worth keeping:** before a seed or fixture claims that two texts share a rule, read both texts; before it claims a text is a prompt, find the code path that sends it to an agent.

## Closed

The work it describes has ended. Seed spec correction. (commit 14faeec82 and the composition box seed (prompt-engineering graph landed))
