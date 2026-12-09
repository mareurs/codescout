---
kind: entry
status: open
title: 'IL2 `edit_file` used for structural Rust/Python edits (`fn `, `def `): 131 refusals in 14 days'
created: 2026-11-08
entry_kind: friction
status_since: 2026-11-08
---

### U-56 — IL2 `edit_file` used for structural Rust/Python edits (`fn `, `def `): 131 refusals in 14 days

**Valid:** dated 2026-11-08

**When:** Pika audit, window 2026-10-25..2026-11-08, `err_family='il2_structural_edit'`.

**Pattern (Iron Law 2):** `edit_file` whose new text contains function definitions, e.g. adding `#[tokio::test] async fn ...` test functions with a doc comment.

**Tool called:** `edit_file` with a `new_string` that opens `/// (l) No location at all contradicts the request ...` then `#[tokio::test] async fn no_locations_at_all_wait...` (verbatim start from `input_json`).

**Should have called:** `edit_code` (LSP-aware insert after a symbol).

**Whistle delivered:** yes, a refusal.

**Recurrence:** 131 in the window (70 in the last 7 days per `pika_observations` id 10), 236 lifetime.

**Severity:** medium. Test-function insertion appears to be the common case; worth checking whether `edit_code insert` after the last test is as cheap as the `edit_file` the model reaches for.

**Status:** open.
