---
kind: entry
status: fixed-verified
title: box add --relates-to refuses <box>/<collection>/<key> as 'not a valid document key', and the remedy says only 'box list', not to drop the address
closed: 2026-12-29
created: 2026-12-26
entry_kind: friction
friction_kind: other
log:
- '2026-12-26 inbox created codescout:7ad436d6-1b19-415e-9dc8-5b34b7b0d57f'
- '2026-12-29 inbox -> fixed-verified codescout:9bb52739-139c-415c-b94d-93334dcc2d2c'
session: 7ad436d6-1b19-415e-9dc8-5b34b7b0d57f
severity: low
status_since: 2026-12-29
tool: run_command
---

No detail given.

## Now

Fixed on `experiments` in merge `57693e5b2` (commits `0f0f0cde5`, `973d3b8dc`, `da9f06468`, `03806b4ff`; Opus High r4 `APPROVE`; post-merge `32/32` lib tests + `cli_box` E2E + `clippy --lib -- -D warnings` green):

- `src/librarian/kg/hydrate.rs`: added `resolve_qualified_target` and `resolve_relation_target` supporting full and whole-segment suffix `<box>/<collection>/<key>` (with optional `[[...]]` and `:TOKEN`) across `--rel`, `--relates-to`, `--unrel`, and JSON `relations`. Unambiguous local targets normalize to bare `<key>` with an `understood:` note; wrong-collection, missing-in-collection, unknown-collection, file-path, and shared-stem (`AmbiguousKey`) targets refuse honestly with actionable remedies naming the actual collection / instructing to drop the address prefix (preserving `:TOKEN` and 1-slash cross-repo citations, and preserving literal `[[box/collection/key]]` removal on `--unrel`).

Pending: live verification on an installed release binary to close `fixed-verified`.

## Closed

Live-verified on installed release binary `a8b7bc07b` (merged `57693e5b2`) in a scratch git repo:
- `codescout box b/b add --relates-to a/a/2026-12-29-iife-a` succeeded, spliced `[[2026-12-29-iife-a]]`, and printed `understood: relates_to: a/a/2026-12-29-iife-a read as 2026-12-29-iife-a`.
