---
kind: entry
status: open
title: The hint of the closed-entry refusal omits extra.revisit_by for a blocked status
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:913e8652-e7da-47b8-88c6-4136c700c948'
source: closing of the close-refusal residual, 2026-11-22 (fix 64a328dec and b011e4d22)
status_since: 2026-11-22
---

**Open.** The refusal of `box_close_with` (`src/memory/intent/boxes.rs`, the `refuse` after `find_entry`) for an entry that is closed already says that a status change of a closed entry is `doc(action="update", id="<id>", patch={status: …})`. When the new status is a blocked one (for example `parked`), `apply_status` (`src/librarian/lifecycle/write.rs`) needs `extra: {revisit_by}` and refuses with `RevisitMissing` without it. The hint says nothing of that, so the caller who follows it to the letter meets a second refusal.

Also: on the command line the hint is MCP syntax and a bare `edit`. It gives no pasteable `codescout box <key> edit <entry> --old T --new T`.

What would close it: the hint names `extra.revisit_by` for a blocked status, or leaves the blocked case to the `doc` refusal and says so; and the CLI route prints the `codescout box <key> edit <entry> --old T --new T` form beside (or in place of) the MCP form.

**Came from.** The fix `64a328dec` + `b011e4d22`: `close` of an entry that is closed already is refused on both routes.
