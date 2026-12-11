---
kind: entry
status: fixed
title: ADR heal prints an ambiguous collection name in the anchor repair command
closed: 2026-12-11
created: 2026-12-11
entry_kind: bug
log:
- '2026-12-11 fixed created codescout:anonymous'
severity: low
status_since: 2026-12-11
anchors:
- docs/boxes/knowledge/adr/scripts/heal.py#_reaffirm_line sha256:dc06a87ffbc37ec814c2839ba9e833aa162d825d8aa6e470bd4968702775d32a
---

## Reproduction

Two ADR collections, `one/adr` and `two/adr`, share a leaf name. A decision in `one/adr` had a whole-file anchor to a moved Rust file and a second anchor that was still current. `check` suggested a bare `reaffirm --anchor`, and `heal --dry-run` printed `codescout box adr reaffirm ...`. Running the exact command failed because `adr` named both collections.

## Fix and verification

`check` points a detected move to the current collection's `heal --dry-run`. Its manual repair message says to pass each target to keep. `heal` takes the fully qualified collection address from the verb context and includes the retained anchors in the command.

In the same fixture the emitted command ran and the entry kept the second anchor. For an unresolved move, the preview reported manual repair. The `check` and `heal` Python suites passed.

`./scripts/gate.sh --check` passed.

## Fix provenance

- **SHA:** `f06a1dfe77be2007248f7279765d41a0f6b0fad8`
- **patch-id:** `696d6ba8bf04bb7f7589bcb69c0c70764e99bdb8`
