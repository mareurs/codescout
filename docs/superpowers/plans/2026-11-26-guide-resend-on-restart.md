# Guide re-send on restart and return-home — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Stop re-sending the whole `project-activation-bootstrap` guide on a server restart and on a return to the home root.

**Architecture:** A return to the home root skips the re-arm. A restart re-arms as today, but a one-shot, non-persisted ledger flag makes `emit_session_opener` ship a short reminder instead of the whole guide.

**Tech Stack:** Rust, `src/tools/config/mod.rs`, `src/tools/guide_ledger.rs`, `src/engines/emitters.rs`, `src/server.rs`.

**Spec:** `docs/superpowers/specs/2026-11-26-guide-resend-on-restart-design.md`

## Global Constraints

- No push. Commit own work at once; the gate is `./scripts/gate.sh` before completion; targeted tests via `scripts/with-slot.sh cargo test`.
- Writes in the main repo need `workspace="/home/marius/work/claude/codescout"` (git worktrees exist).
- `src/tools/guide_ledger.rs` belongs to peer session `codescout-d6` (`f25ed590-cec2-4d5a-a86d-56f3158f5172`). Task 2 needs its consent or its own edit; ask with `post_notice(to=...)` and rebase on its SHA.
- No ledger-file format change: the flag is never persisted (Ruling 2).
- Prompt text states the current situation only, no history. A prompt-surface change follows `src/prompts/README.md` (check whether `ONBOARDING_VERSION` applies).
- Compaction, `/clear`, and rendezvous-less `workspace(activate)` (`clear(Activate)`) keep sending the whole guide.

## Review Focus

- Restart with a subagent as the first caller: the subagent gets the short body, the flag stays for the next non-subagent call.
- Two restarts in a row: the second restart must still give a reminder, not nothing and not the whole guide.
- Restart, then a compaction: `clear(PostCompact)` must drop the flag so the whole guide ships.
- A different-project restart: the reminder alone ships (the old test asserted the whole guide).
- Anonymous ledger (no session id): no flag, no behaviour change.

---

### Task 1: Return to the home root does not re-arm

**Files:**
- Modify: `src/tools/config/mod.rs` (the `switched` / `re_arm(PROJECT_SCOPED, ProjectSwitch)` block, ~lines 315-340)
- Test: `src/tools/config/tests.rs::returning_to_the_home_root_does_not_resend_the_bootstrap_guide` (exists, uncommitted, red at line 290)

**Interfaces:**
- Consumes: `Agent::home_root(&self) -> Option<PathBuf>` (async, "the first project activated in this session").
- Produces: nothing new.

- [ ] **Step 1: Re-run the red test.** `scripts/with-slot.sh cargo test --lib returning_to_the_home_root -- --nocapture`. Expected: FAIL at the "way back to the home root" assertion.
- [ ] **Step 2: In the rendezvous-active branch, re-arm only when `switched && Some(root.as_path()) != home_root.as_deref()`.** Read `home_root` before `Agent::activate`, next to `switched`. The shut-gate branch keeps `clear(Activate)`.
- [ ] **Step 3: Run the config tests.** `scripts/with-slot.sh cargo test --lib tools::config`. Expected: PASS, including the foreign-root half and `rendezvous_gate_open_withholds_the_rearm_a_shut_gate_performs`.
- [ ] **Step 4: Commit** `src/tools/config/mod.rs src/tools/config/tests.rs` — "fix(activate): a return to the home root does not re-send the bootstrap guide".

### Task 2: One-shot restart-reminder flag on the ledger (peer-owned file)

**Files:**
- Modify: `src/tools/guide_ledger.rs` (`GuideLedger` struct, both constructors, `clear`)
- Test: same file, `tests` module

**Interfaces:**
- Produces: `GuideLedger::set_restart_reminder(&mut self, on: bool)` and `GuideLedger::take_restart_reminder(&mut self) -> bool` (returns the flag and resets it). The field is not in `persist` and not in `load`.

- [ ] **Step 1: Ask the peer.** `post_notice(to="f25ed590-cec2-4d5a-a86d-56f3158f5172", title=..., body=...)`: name the two methods and the file; ask whether it adds them or lets us. Do not edit before the answer.
- [ ] **Step 2: Write failing tests:** `restart_reminder_is_taken_once` (set, take → true, take → false); `restart_reminder_is_not_persisted` (set, persist via an insert, `load` the same id → take is false); `clear_drops_the_restart_reminder` (`clear(RearmCause::PostCompact)` then take → false).
- [ ] **Step 3: Implement** the field `restart_reminder: bool` (default false in `load` and `anonymous`), the two methods, and the reset inside `clear`. Run `scripts/with-slot.sh cargo test --lib guide_ledger`. Expected: PASS.
- [ ] **Step 4: Commit** (peer's file: commit only your hunk, per the shared-checkout sequence) and tell the peer the SHA.

### Task 3: Restart ships a reminder

**Files:**
- Modify: `src/server.rs` (construction block ~548-558); `src/engines/emitters.rs::emit_session_opener`; `src/prompts/mod.rs` and a new body file beside `src/prompts/guides/project-activation-bootstrap-subagent.md`; `GuideDeliveryShape` (`src/tools/core/guide_emit.rs`) gets a `Reminder` variant, and each `match` on it is updated.
- Test: `src/server.rs` tests `a_same_project_restart_also_rearms_the_bootstrap` and `a_restart_against_a_different_project_reopens_the_session` (both change); a new emitter test.

**Interfaces:**
- Consumes: `GuideLedger::take_restart_reminder`, `set_restart_reminder` (Task 2).
- Produces: `GuideDeliveryShape::Reminder`; a reminder block built the way `subagent_opener_block` builds the short body.
- Reminder text (about 150 bytes, exactly): ``Session restarted. Load what this project knows: `memory(action="list")`, then the topics for your task. Run reconnaissance before a contract change.``

- [ ] **Step 1: Write failing tests.** (a) Same-project restart: the first call carries the reminder text and does not carry the guide body (`content_carries_guide_body` false); `librarian` stays in the ledger. (b) Different-project restart: same assertions. (c) Emitter: with the flag set and `caller_is_subagent` true, the subagent body ships and the flag stays set; then a non-subagent call ships the reminder, and a second one declines. Run them; expected FAIL.
- [ ] **Step 2: Implement.** `server.rs`: after the existing `re_arm`, call `led.set_restart_reminder(true)`; update the comment (it says "costs one re-send"). `emit_session_opener`: after the subagent branch, `if ledger.take_restart_reminder()` insert the topic and return `Claimed` with `GuideDeliveryShape::Reminder` and the reminder block. Update the doc comment of the emitter.
- [ ] **Step 3: Run** `scripts/with-slot.sh cargo test --lib server::tests::a_ -- restart` and the emitter and ledger tests. Expected: PASS.
- [ ] **Step 4: Run `./scripts/gate.sh`.** Expected: green. Check `src/prompts/README.md` for the `ONBOARDING_VERSION` rule.
- [ ] **Step 5: Measure** with `.codescout/usage.db`: after one real restart, the engine `session-opener` delivery has the new shape and about 150 bytes. Then commit "feat(guide): a server restart ships a two-line reminder, not the whole guide".
