---
kind: entry
status: done
title: The spec's per-block delivery shape is not attributable at the coordinator — keys are per engine, not per block
closed: 2026-12-17
created: 2026-09-26
entry_kind: friction
log:
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-16 — The spec's per-block delivery shape is not attributable at the coordinator — keys are per engine, not per block

**Observed:** 2026-09-26, scouting the plan for `docs/superpowers/specs/2026-09-26-system1-base-rate-measurement-design.md`, § *Prospective codescout additions*, before writing its tasks.

**When:** turning the spec's `deliveries_json` into a plan task.

**Expected:** what the spec (written in this session, `4caa3968`) says: an array of `{engine, ledger_key, sha256, bytes}`, **one entry per block** the engine coordinator attached.

**Got:**
- `run_post_in` (`src/engines/coordinator.rs`) sees each engine's `Emitted::Claimed(Emission { hint, blocks })` and nothing else.
- The keys each engine inserts go straight into `GuideLedger`, whose `emitted` map is private with no non-test accessor (`src/tools/guide_ledger.rs`).
- So the coordinator can learn which keys an **engine** added, by diffing a key snapshot before and after that engine runs. It cannot learn which key belongs to which **block**.
- The per-block shape needs every emitter to report its own pairs: three sites instead of one, for no gain to the spec's purpose.

**Probable cause:** the spec's shape was written from the consumer's side without reading the producer's return type.

**Workaround:** the plan (`a2d62589fc638396`, Task 2) records **one entry per claiming engine**: `{engine, ledger_keys[], blocks[{sha256, bytes}], hint}`. Task 3 amends the spec to match. The spec's purpose, which engine delivered what with `[]` versus NULL, is unchanged.

**Severity:** med — the spec's shape would have forced either a re-design mid-task or three emitter changes a reviewer would have rejected.

**Status:** mitigated

**Valid:** dated 2026-09-26

**Rests on:** a data shape is designed against what the producer returns, not only against what the consumer wants.

**Fix idea / Pointer:** the plan's Task 3, Step 3 (b).

---

**Index row:** | F-16 | 2026-09-26 | med | plan-prose | mitigated | The spec's per-block delivery shape is not attributable at the coordinator — keys are per engine, not per block |

## Closed

Swept 2026-12-17 (D16). DeliveryRecord in src/usage/deliveries.rs:30 holds one record per engine with ledger_keys and blocks, as the entry planned.
