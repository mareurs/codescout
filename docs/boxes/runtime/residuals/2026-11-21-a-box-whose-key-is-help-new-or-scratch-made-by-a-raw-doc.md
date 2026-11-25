---
kind: entry
status: done
title: A box whose key is help, new or scratch, made by a raw doc create, is unreachable and nothing reports it
closed: 2026-11-22
created: 2026-11-21
direction: box
entry_kind: residual
log:
- '2026-11-21 open created codescout:150acfa9-7af0-461a-b307-7948c276939a'
- '2026-11-22 open -> done codescout:307e4c30-86c4-44d3-8d16-8f85001da61e'
source: src/cli/boxes/core.rs
status_since: 2026-11-22
---

**Open. Offered to session 913e8652 on 2026-11-22 (notice 109) to fold into Task 9 of the box core part 2 plan, which edits `check.rs`; do not start it in a separate commit.** `RESERVED_KEYS` in `src/cli/boxes/core.rs` (`help`, `new`, `scratch`) is read only by `door_input` of `codescout box new`. The dispatcher hard-codes `help` and `new` in `src/cli/boxes/mod.rs`, and the door does not refuse these keys. A box with one of those keys, made by a raw `doc create` or by a script, is then unreachable: `codescout box new` lists templates, and `codescout box new list` looks for a template named `list`. No such box exists in this repository (checked: `docs/trackers/*/{new,scratch,help}`).

**Came from.** The final review of box templates (Opus, finding 6, confidence high).

**What would close it.** A finding of the root `check` for a box whose key is in `RESERVED_KEYS`, and optionally a refusal of those keys in the door's key rule. `scratch` stays reachable until build step 3 gives it a meaning.

## Now

2026-11-22: `check` reports a box keyed `help` or `new` through `findings()`/`check_box()` only (box core part 2, `src/cli/boxes/check.rs`); the binary answers `codescout box help` and `codescout box new` before it looks up a box, so no CLI path shows the finding. The entry stays open until the root view (`open_root`, `src/cli/boxes/open.rs`) or a root check marks such a box.

## Closed

Closed 2026-11-22. The finding this entry asked for exists: `root_problems` in `src/cli/boxes/root.rs` (commit e276e6fde) reports a live box whose key `is_reserved_key` names, and `door_input` of `codescout box new` refuses those keys. Verified live on a throwaway project: `codescout box check --json` listed `help`, `new` and `scratch` as "the box K is unreachable". The integration test `root_check_reports_findings_and_candidates` (`tests/cli_box.rs`) now holds a box keyed `help`, a `RESERVED_KEYS` word that is no core verb, beside the box keyed `list`.
