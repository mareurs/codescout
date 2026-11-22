---
kind: entry
status: done
title: 'The CLI close of a closed entry is refused and memory(action=close) closes it again: the two routes differ'
closed: 2026-11-22
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:913e8652-e7da-47b8-88c6-4136c700c948'
- '2026-11-22 open -> done codescout:913e8652-e7da-47b8-88c6-4136c700c948'
source: final review of box core part 2, integration of 2026-11-22
status_since: 2026-11-22
---

**Open. Decision for the operator.** The CLI `close` refuses an entry that is already terminal (`already_closed` in `src/cli/boxes/write.rs`, line 896). `memory(action="close")` (`box_close_with` in `src/memory/intent/boxes.rs`) closes it again and replaces its `## Closed` section. Two Task 1 tests pin the MCP re-close: `a_closed_entry_is_not_listed_and_close_still_finds_it` and `box_close_writes_the_closed_section_and_the_status`. The spec (`docs/superpowers/specs/2026-11-21-box-core-verbs-design.md`, section 4) says both routes run one implementation.

Either answer, with its cost:

- The refusal moves into `box_close_with`: both routes refuse a re-close, the spec holds, and the two tests flip; the non-exhaustive `matches!(change, Change::Close { .. })` in the CLI goes. The `## Closed` text of the first close is never replaced.
- The CLI re-closes too: the CLI loses its guard against a double close that overwrites the `## Closed` text of the first close.

The final reviewer leans to the first. Also: the MCP list names the counts it leaves out `not_listed`, and the CLI `--json` names them `hidden`; one name would serve both routes.

**Came from.** The final review of box core part 2 (Opus), Task 10 of `docs/superpowers/plans/2026-11-21-box-core-part-2-writes.md`, Ruling 15.

## Closed

2026-11-22: Fixed in 64a328dec: `box_close_with` refuses an entry that is closed already, on both routes; the CLI copy `already_closed` is removed and `memory(action="close")` refuses too.
