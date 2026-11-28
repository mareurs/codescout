---
kind: entry
status: done-archived
title: 'BL-40: every drift check asks whether the body kept up with params, never the reverse'
closed: 2026-11-26
created: 2026-11-26
entry_kind: task
log:
- '2026-11-26 done-archived created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-26
---

**Old id:** BL-40
**Task:** every drift check asks whether the body kept up with params — nothing detects params falling behind a body that ran ahead
**Status:** done-archived
**Phase:** 1
**Bug:** [[2026-08-18-no-check-detects-a-body-that-has-run-ahead-of-params]]
**Next:** Add `params_behind_body` to `src/librarian/tools/doctor.rs` beside `scan_snapshot_drift`, reusing the `claimed` and `in_body` sets it already builds — the change is the opposite difference plus a message whose remedy points at `append_entry`, NOT at a body edit (getting that backwards would delete the newer record). Write `params_behind_body_is_silent_when_params_is_the_superset` first: it proves the two checks are not the same check twice. Report ids only, not statuses — a status comparison needs text matching against a rendered column and is a separate decision. Measured: `windows-platform-support.md` params held 29 rows to the body's 35, with WIN-28/29 stale at `open` when both are `fixed`; generating step-4a's headings from params would have published two wrong statuses and dropped six entries.

### BL-40 — every drift check asks whether the body kept up with params, never the reverse
<!-- audit-doc-refs:ignore-refs `bde782f4cc52ac22` — these ids are the SUBJECT of the prose below, not citations: the sentence records that the id DIED. Repointing one rewrites its own claim into something true and meaningless, and there is no inline escape — `backticks` are scanned by design (extract.rs), so a named suppression is the only way to say "mentioned, not cited". -->

**done** `87f3b936` — `params_behind_body` in `doctor`, same two sets subtracted the other way. Ids only; the message names `append_entry` and says explicitly not to re-render from params, because that is `snapshot_drift`'s remedy and here it would delete the newer record. Deliberately **not** gated on `body_keeps_snapshot` — that gate is right for the row question and would silence a body id the catalog has never seen, which is the whole finding. Also extracted `params_backed_ledgers`, since this would have been the third hand-rolled copy of a 45-line preamble shared by three checks that must agree on what a ledger is.

Found by nearly publishing from the stale side: `windows-platform-support.md` had 29 params rows against 35 in the body, with two statuses stale, and `append_entry`'s `warning` was the only surface that could see this direction — only during an append, which that ledger had not had since the divergence. On its first live run the check fired **twice**: the WIN case, and `mirela/…/solver-invariants.md` at 10 of 68, a different repo no surface had ever reported. Data repair for both → **[[2026-11-26-bl-42-data-repair-rows-live-in-a-body-and-in-no-params-row:BL-42]]**.

Bug file archived; its id was re-keyed `bde782f4cc52ac22` → `0808a5251625e6db` by the move. *(Moved out of the queue table 2026-09-13; the rest of that cell — the two first-run firings and the second repo — is already stated above, so only the archive fact was carried over.)*
