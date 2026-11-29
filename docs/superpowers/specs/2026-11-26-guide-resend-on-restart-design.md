---
anchors:
- src/engines/emitters.rs#emit_session_opener sha256:eae97e80ee6921b68bced8ea67d42c6d70c9a76a28d4508740876c9b7a83ad80
- src/tools/core/guide_emit.rs#GuideDeliveryShape sha256:16bfbac2111cde401c2461315526c26e6fdbdfe21625aca9467dc9e8db2fc4c9
- src/tools/config/mod.rs#impl Tool for ActivateProject/call sha256:78e4d330be06398c144c485ae6beea5c2b8911232ff84b818e7b47c951cf6d6a
---

# Stop re-sending the bootstrap guide on restart and return-home (short design)

## Intent and why
The `project-activation-bootstrap` guide (1,662 bytes) was re-sent 59 times in 48 h.
53 of those were `project_switch`: 27 after a server restart, 26 after a same-process
`workspace(activate)` (14 of them back to the home root). The model already holds the guide
in a restart or a return home, so the bytes are waste. We restart often, so the waste repeats.

## Goals
- Any server restart (same project or different) sends a short reminder (about 150 bytes), not the whole guide.
  The server cannot tell the two apart at construction (Ruling 2: the root is not persisted),
  and the guide text is project-agnostic, so one reminder serves both.
- Returning to the home root in the same process sends nothing.

## Non-goals / anti-goals
- Compaction, `/clear` and a different project still send the whole guide. The model has lost it there.
- No new marker in the ledger file (Ruling 2 rejected that).
- The model must never end a session with no way to learn the guide.

## Approaches
1. Skip on restart: nothing sent. Cheapest, but a restart after a context loss starves the model.
2. Short reminder on restart, nothing on return home (chosen, recommended): cheap, cannot starve.
3. Marker in the ledger file: rejected by Ruling 2.

## Design
- `src/tools/config/mod.rs` (~320-340): when the switch target equals `Agent::home_root`, do not re-arm.
  The existing red test `returning_to_the_home_root_does_not_resend_the_bootstrap_guide`
  (`src/tools/config/tests.rs`) pins this and stays.
- `src/server.rs` (~557): the construction-time re-arm keeps its cause. `emit_session_opener`
  (`src/engines/emitters.rs`) gets a third delivery shape for that cause: a two-line reminder
  (load `memory(action="list")`, run reconnaissance before a contract change).
  `a_same_project_restart_also_rearms_the_bootstrap` changes to assert the reminder body.
- Ledger API stays as it is. The peer session `codescout-d6` owns `src/tools/guide_ledger.rs`;
  if a cause value is needed, ask the peer first.

## Left to the builder
Exact reminder wording, the `GuideDeliveryShape` variant name, and how the cause reaches the emitter.
Gate: `./scripts/gate.sh` before completion. No push.
