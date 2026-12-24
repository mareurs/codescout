---
kind: entry
status: done
title: 'identity-e5-e8: decision D8 omits the params file home that E6 plan R21 assigns to E7'
closed: 2026-12-24
created: 2026-11-24
entry_kind: friction
log:
- '2026-11-24 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
- '2026-12-24 open -> done codescout:f89fb351-d513-4860-a36f-08913d1233cd'
status_since: 2026-12-24
---

**What happened:** D8 of `docs/research/2026-11-22-artifact-identity-e6-e8-remeasure.md` splits E7 into move (E7a), overlay (E7b) and guard (E7c), with no params item. The E6 plan R21 (`docs/superpowers/plans/2026-11-23-artifact-identity-plan-e6-derived-writes.md:72`) keeps `append_entry` with an entry collection, `update_entry` and `augment` on old-catalog params and says "moving params out of the catalog is E7". On experiments at 4c37c480f the overlay is still load-bearing for E6b: `old_row.rs:263` forks a shadow row through `worktree::resolve_write_target`, and `merge_worktree.rs:767` grafts it back. `move`, `rekey_prefix`, `gather` and `graft` still resolve through old rows (`mv.rs:413` `artifact::get`); on a stopped checkout a rowless document is refused with `ROWS_STOPPED_REMEDY` (`old_row.rs:395`), whose only remedy is the rollback switch. The guard oracle still reads `catalog::augmentation::get` (`adapter.rs:64`).

**What I did:** Treat the E7 scope as move + overlay + guard + a file home for params (and for the typed events and links that the overlay forks). The E7b overlay cannot go before typed state has a file home, because E6b's worktree fork uses it.

**Worth keeping:** A split decided before a later plan's rulings can lose an item that the later plan deferred to it; re-read the later plan's "is E7" lines before scoping E7.

## Closed

The work it describes has ended. E7/E8 scoping note; the series has landed. (src/librarian/catalog/ no longer exists (e6b8d3df1))
