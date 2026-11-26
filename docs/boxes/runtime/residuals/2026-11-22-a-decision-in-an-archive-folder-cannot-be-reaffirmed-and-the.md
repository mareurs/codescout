---
kind: entry
status: done
title: A decision in an archive folder cannot be reaffirmed, and the repair commands that name an archived collection cannot run
closed: 2026-11-26
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
- '2026-11-26 open -> done codescout:e3d5a776-3201-4d4e-b1bf-38c3a6e15aea'
source: final review of the box timeline, 2026-11-22
status_since: 2026-11-26
---

**Open.** Edges of decisions in archived folders:

- `reaffirm` refuses an archived entry (`src/cli/boxes/write.rs`, `reaffirm_subject`); the hint names `supersede`. Decided 2026-11-23 under the lenient box API (adr 2026-11-23-a-box-verb-does-what-the-agent-meant-and-says-what-it): it stays a refusal, because the archive is frozen and what the agent means has two readings, restore the decision or replace it; the hint names the second. The other two points of this entry are still open.
- `close_commands` (`src/memory/intent/decisions.rs`) and the `supersedes_target_live` text of `check` (`src/cli/boxes/check.rs`) name `codescout box <box> close <old> superseded`. That command cannot load an archived collection, and when it does run it writes no `**Superseded by:**` line, so `timeline --entry <old>` stops at the old decision.
- No test supersedes an entry in an in-box `<box>/archive/` folder (only `streams/archive/z`), though the `reaffirm` hint recommends `supersede` for it. `place()` gives such a file the role Entry, so it probably works.

## Closed

The three points, checked on 2026-11-26 against the current layout (an `archive` folder inside a collection is a placement error now; an entry is archived by an `archived:` line, and a stream ends with `ended:` where it stands).

1. The `reaffirm` refusal of an archived entry stays a refusal (decided 2026-11-23). Its hint is kind-aware since 30f6bc6d5: a decision gets `supersede`, any other kind gets `add --kind <kind>`.
2. `close <old> superseded`, the command that `check` and `close_commands` name, loads an ended stream and closes the decision there: a cli_box test (3c3995bbe) runs `check`, then the named `close`, and reads `status: superseded`. The other half was real: that close writes no `**Superseded by:**` line, so `timeline --entry <old>` stopped at the old decision (measured: a chain of one item). `chain` now follows the one decision that names the current one in `**Supersedes:**` when the current one names no successor (RED first; two namers give no single replacement and the walk ends). `successor` itself is unchanged, so the judge and the supersession notes read the labels as before.
3. Superseding a decision of an ended stream already has a test: `supersede_within_one_box_and_of_a_decision_in_an_ended_stream` in decisions.rs. The in-box `<box>/archive/` folder the entry names no longer places as an entry.
