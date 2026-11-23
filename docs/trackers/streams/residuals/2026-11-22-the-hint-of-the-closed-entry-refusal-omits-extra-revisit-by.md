---
kind: entry
status: done
title: The hint of the closed-entry refusal omits extra.revisit_by for a blocked status
closed: 2026-11-23
created: 2026-11-22
direction: box
entry_kind: residual
log:
- '2026-11-22 open created codescout:913e8652-e7da-47b8-88c6-4136c700c948'
- '2026-11-23 open -> done codescout:bdaf3063-bde1-42ae-a2a6-feea17ba84c3'
source: closing of the close-refusal residual, 2026-11-22 (fix 64a328dec and b011e4d22)
status_since: 2026-11-23
---

**Open.** The refusal of `box_close_with` (`src/memory/intent/boxes.rs`, the `refuse` after `find_entry`) for an entry that is closed already says that a status change of a closed entry is `doc(action="update", id="<id>", patch={status: …})`. When the new status is a blocked one (for example `parked`), `apply_status` (`src/librarian/lifecycle/write.rs`) needs `extra: {revisit_by}` and refuses with `RevisitMissing` without it. The hint says nothing of that, so the caller who follows it to the letter meets a second refusal.

Also: on the command line the hint is MCP syntax and a bare `edit`. It gives no pasteable `codescout box <key> edit <entry> --old T --new T`.

What would close it: the hint names `extra.revisit_by` for a blocked status, or leaves the blocked case to the `doc` refusal and says so; and the CLI route prints the `codescout box <key> edit <entry> --old T --new T` form beside (or in place of) the MCP form.

**Came from.** The fix `64a328dec` + `b011e4d22`: `close` of an entry that is closed already is refused on both routes.

## Closed

The hint now names `extra={revisit_by: "YYYY-MM-DD"}` for a blocked status, and the test of the second close holds it (`a_closed_entry_is_refused_a_second_close_for_every_terminal_status`, `src/memory/intent/boxes.rs`).

- **SHA:** 1fde7e562 (experiments)
- **patch-id:** 063d07f643a240c4bd1f864bd77c688fb6fe51f9

The pasteable command-line form is not done. It moves to [[2026-11-23-three-edges-of-the-box-write-verbs-stay-open-after-the]], where the reason is written: `edit` changes the text of an entry, not its status.
