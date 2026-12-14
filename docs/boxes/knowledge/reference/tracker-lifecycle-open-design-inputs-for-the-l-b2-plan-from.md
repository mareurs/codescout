---
kind: entry
status: dropped
title: 'Tracker lifecycle: Open design inputs for the L-B2 plan (from the write-core final review)'
closed: 2026-12-13
created: 2026-12-13
entry_kind: reference
log:
- '2026-12-13 in-force created codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
- '2026-12-13 in-force -> dropped codescout:fe51138d-4a63-442e-ae09-6ae7f64fed8d'
status_since: 2026-12-13
---

- I-1 (closed by tools part 1: `update_entry` is the one combined update), I-2 (closed: a past `revisit_by` is refused), I-3 (closed: `valid`, `tags`, `title` are settable; `entry_kind` stays fixed), M-4 and M-5 (closed: problem texts name the remedy; a blank body is the template). Still open: M-6 tags normalisation on create (see Open defects), M-7 reopening an archived entry gives `NonTerminalArchived` (the remedy text for an archived collection is a Minor above).
- Cosmetic, not fixed: `NewEntry` has no `Debug`, `set_date` should be private, the lifecycle `mod.rs` doc does not mention writing, `write/tests.rs` is long (split along its section markers if more tests arrive).
- Rules held by the core: Call A (`change_fields` may delete a stray key the document carries, refuses one it does not); Call B (`change_status` stays strict about a stray key).

**Part of:** [[tracker-lifecycle-what-is-built-and-what-is-parked-updated]]

## Closed

Archived 2026-12-14 at the operator's word. A build log of the tracker lifecycle plans of 2026-11-11 to 2026-11-14; the code it describes is in src/librarian/lifecycle/ (checked: CHECK_NAMES and the write functions match). Its unfiled open defects and parked items are copied to runtime/residuals, entry 2026-12-13-lifecycle-code-open-defects-and-parked-items-copied-from-an.
