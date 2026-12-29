---
kind: entry
status: fixed-verified
title: 'box reaffirm refuses an entry whose anchor file is also held by a live entry of another box, and --distinct-from <box/collection/key> does not clear it: both entries stay suspect'
closed: 2026-12-29
created: 2026-12-28
entry_kind: friction
friction_kind: other
log:
- '2026-12-28 inbox created codescout:25f7cd93-3626-49d9-90ca-c61fdf5ca605'
- '2026-12-29 inbox -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
session: 25f7cd93-3626-49d9-90ca-c61fdf5ca605
severity: low
status_since: 2026-12-29
tool: box
---

No detail given.

## Now

Fixed on `experiments` in merge `57693e5b2` (commits `0f0f0cde5`, `973d3b8dc`, `da9f06468`, `03806b4ff`; Opus High r4 `APPROVE`; post-merge `32/32` lib tests + `cli_box` E2E `box_reaffirm_with_address_qualified_distinct_from_clears_cross_box_anchor_clash_and_both_suspects` + `clippy --lib -- -D warnings` green):

- `src/librarian/kg/hydrate.rs` (`resolve_distinct_from_targets`) + `src/memory/intent/{boxes.rs,decisions.rs}` + `src/cli/boxes/{write.rs,write/rewrite.rs}`: `--distinct-from` (and JSON `distinct_from`) now normalizes full and suffix `<box>/<collection>/<key>` (and bracketed `[[...]]`) to the bare entry key with an `understood:` note across `reaffirm`, `add`, `edit`, and `supersede` (refusing wrong/missing/unknown collections and shared stems honestly). Reaffirming the first cross-box suspect entry with `--distinct-from <box>/<collection>/<key>` clears the clash and persists `**Relates to:** [[<key>]]`, allowing the peer entry's subsequent `reaffirm` to succeed symmetrically.

Pending: live verification on an installed release binary to close `fixed-verified`.

## Closed

Live-verified on installed release binary `a8b7bc07b` (merged `57693e5b2`) in a scratch git repo with two cross-box decisions anchored on `file.js#helper`:
- `codescout box b/b reaffirm 2026-12-29-clash-b --distinct-from a/a/2026-12-29-iife-a` printed `understood: distinct_from: a/a/2026-12-29-iife-a read as 2026-12-29-iife-a` and succeeded.
- Subsequent `codescout box a/a reaffirm 2026-12-29-iife-a` succeeded symmetrically.
