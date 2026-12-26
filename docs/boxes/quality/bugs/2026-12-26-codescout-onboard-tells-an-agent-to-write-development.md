---
kind: entry
status: fixed
title: codescout onboard tells an agent to write development-commands and gotchas into the deprecated topic store of a repository that has the memories box
anchors:
- src/tools/onboarding.rs#handle_already_onboarded sha256:fe1bd37271f3ddfda28b3ea87b1fdb71881c2a2f45de158cdfb1cb9f73813b0b
- src/tools/onboarding.rs#AGENT_MEMORIES sha256:624fb3e665f0007411a7a5c17e2c4335cd0ece7b02ae103e7ceccef389b3a223
closed: 2026-12-26
created: 2026-12-26
entry_kind: bug
log:
- '2026-12-26 open created codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-26 open -> landed codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
- '2026-12-26 landed -> fixed codescout:59df1e7e-f75a-4a41-b086-16e868a5d3b5'
severity: med
status_since: 2026-12-26
---

**Observed (2026-12-26, HEAD 8b8bec805).** `codescout onboard` in this repository prints:

> Already onboarded. […] `memory(action="list")` lists the memories. Not written yet: `development-commands` and `gotchas`; write them with `memory(action="write")`.

Both exist. `development-commands` is an entry of `memories/core`, and the gotchas are entries of `knowledge/laws`.

**Why it matters.** An agent that obeys writes two topics into `.codescout/memories/`, the store that [[2026-12-21-repo-memories-live-in-the-memories-box-with-agent-chosen]] deprecated here. The repository then holds two copies of `development-commands`.

**Cause.** `handle_already_onboarded` (`src/tools/onboarding.rs`) compares `AGENT_MEMORIES` with `p.memory.list()`, the topic store alone. The project map already prefers a `memories/` box (`has_memories_box`, `src/map/mod.rs`); this path has no such check.

**Direction, not decided.** With a `memories/` box present, name no missing topic and point at `codescout box memories`. The first-run prompt (`onboarding_prompt` slice, segments `memory-development-commands` and `memory-gotchas`) also writes topics: whether a new repository should start with the box is a question for the ADR's owner.

**Fix test.** A project with `docs/boxes/memories/core/` and only the `onboarding` topic: the message names no missing memory. The control without the box still names both.

## Fix provenance

- **SHA:** `4577437ab04716f09662dd57ac4aaea56fd4f028` (`fix/onboard-memories-box`)
- **patch-id:** `0923f5965cbd16b107aa313e0bf77195dfa26443`

## Closed

Fixed for a project that has the box: the line points at codescout box memories and names nothing to write. The test failed on the old code with the quoted line. What a new repository starts with (the first-run prompt) is unchanged and is a question for the operator.
