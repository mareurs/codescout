---
kind: entry
status: done
title: 'identity-e5-e8: the file home for typed state is already designed in the spec and built as the cutover tool'
closed: 2026-12-24
created: 2026-11-24
entry_kind: win
log:
- '2026-11-24 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** I set out to design "a file home for typed state" (params, events, links, written citations) for E7/E8 after decision D11. The spec `docs/superpowers/specs/2026-11-11-repo-relative-artifact-key-design.md` already decides it ("The store boundary" table; "Writes"; "Cutover": one migration window, best effort, nothing runs against both setups), and `src/librarian/cutover/` (12,455 lines in 14 files: entries, events into `## Events`, links as relation lines, sidecars, rename, rewrite, report) implements the export as `codescout cutover plan|export|build`. A dry run on codescout at 01b4ddf3bb53 against a `.backup` snapshot of the old catalog (the live file has a `-wal`, which `plan` refuses) exits 0: params_entry 104 moved / 18 exported / 423 unrecoverable (almost all "frozen: code names its path"), params_other 23 unrecoverable, events 27 and observations 24 unrecoverable (mostly "not a single-writer document"), manual_link 5 moved / 5 frozen, write_cite 13 "stays a catalog row", rename 4 / 66 (53 key collisions), citation 2,162 rewritten / 4,229 unrecoverable (1,142 ambiguous).

**What I did:** Dropped the design brainstorm. The E7/E8 plan starts from the spec's store boundary and the cutover report; the open questions are the report's gaps, not the file format.

**Worth keeping:** Without the scout I would have offered the operator 2-3 new file formats for state that the spec already places, and a plan that re-built a 12,455-line tool. Before designing a "home" for state, grep the spec for the state's name and `src/` for a tool that already moves it.

## Closed

The work it describes has ended. Design brainstorm that was dropped; the cutover work has landed. (src/librarian/catalog/ no longer exists (e6b8d3df1))
