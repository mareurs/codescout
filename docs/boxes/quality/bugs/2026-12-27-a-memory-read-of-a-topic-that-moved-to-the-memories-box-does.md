---
kind: entry
status: fixed
title: A memory read of a topic that moved to the memories box does not name the box
anchors:
- src/tools/memory/mod.rs#topic_not_found_error sha256:226467ec7d0cc8924141e90a48d8703643499735c7f3fc0ef4d10a8a00a39195
closed: 2026-12-27
created: 2026-12-27
entry_kind: bug
log:
- '2026-12-27 open created codescout:80327372-c300-4adc-aa9c-a146c530bfbf'
- '2026-12-27 open -> taken codescout:80327372-c300-4adc-aa9c-a146c530bfbf'
- '2026-12-27 taken -> landed codescout:80327372-c300-4adc-aa9c-a146c530bfbf'
- '2026-12-27 landed -> fixed codescout:80327372-c300-4adc-aa9c-a146c530bfbf'
severity: med
status_since: 2026-12-27
---

**Summary:** In a project with a memories box, `memory(action="read")` of a topic that moved to the box answers "topic 'conventions' not found — hint: 1 topic(s) available" and names only `onboarding`. A read by `query` answers success with `onboarding` at similarity 0.19. Neither names `codescout box memories`, where `conventions` is a live entry.

**Measured (`.codescout/usage.db`, 2026-12-21 to 2026-12-27):** 31 of 38 `memory(read)` calls failed, in 12 sessions; 30 are a missing topic, 1 an unknown project id. In 11 of the 12 sessions no later shell command holds `box memories`. (A session can also reach the files by `tree` or `grep`; at least three listed or searched `docs/boxes/memories/core`.)

**Who asks:** 9 of the 12 sessions are an external read-only agent whose fixed start prompt named `architecture`, `conventions`, `gotchas`; that prompt was corrected on 2026-12-25 and names the memories box first. The others are two sessions and a subagent that guessed a topic or a project id, so the miss stays reachable.

**Cause:** `topic_not_found_error` (`src/tools/memory/mod.rs`) knows only the topic store.

**Fix direction:** when the project has a memories box (`MapSources::has_memories_box`, which onboarding already uses), the hint of a miss names `codescout box memories list`, and a read by `query` adds the same line. ADR [[2026-12-21-repo-memories-live-in-the-memories-box-with-agent-chosen]] keeps the topic store as a fallback, so this adds no second store.

**Same drift in text:** `docs/TEAM-ONBOARDING.md` tells a reader to read the topics `architecture`, `conventions`, `gotchas`, which do not exist here.

## Fix provenance

- **SHA:** `aeb339132cf9e928d33897cde6444a4839975ed3` (`experiments`)
- **patch-id:** `f39d49589cfc28e8a99225ffd325aec5d04bd667`

## Closed

A miss by topic and a read by query both name `codescout box memories` in a project that has the box. Regression tests in `src/tools/memory/tests/read_miss.rs`, red on the old code and green on the new.
