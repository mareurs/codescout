---
kind: entry
status: open
title: A decision in an archive folder cannot be reaffirmed, and the repair commands that name an archived collection cannot run
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:c49182f2-8453-42a6-ac0e-5ec4bc58f43a'
source: final review of the box timeline, 2026-11-22
status_since: 2026-11-22
---

**Open.** Edges of decisions in archived folders:

- `reaffirm` refuses an archived entry (`src/cli/boxes/write.rs`, `reaffirm_subject`); the hint names `supersede`. Decided 2026-11-23 under the lenient box API (adr 2026-11-23-a-box-verb-does-what-the-agent-meant-and-says-what-it): it stays a refusal, because the archive is frozen and what the agent means has two readings, restore the decision or replace it; the hint names the second. The other two points of this entry are still open.
- `close_commands` (`src/memory/intent/decisions.rs`) and the `supersedes_target_live` text of `check` (`src/cli/boxes/check.rs`) name `codescout box <box> close <old> superseded`. That command cannot load an archived collection, and when it does run it writes no `**Superseded by:**` line, so `timeline --entry <old>` stops at the old decision.
- No test supersedes an entry in an in-box `<box>/archive/` folder (only `streams/archive/z`), though the `reaffirm` hint recommends `supersede` for it. `place()` gives such a file the role Entry, so it probably works.
