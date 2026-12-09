---
kind: entry
status: held
title: 'A-12: get_guide bodies: agent-agnostic cut + one API fix shipped; two librarian.md rules settled by a'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 held created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-12
**Date:** 2026-07-07
**Artifact:** all 9 `src/prompts/guides/*.md` bodies + `librarian.md` auto-inject surfacing
**Gap:** 9 guide bodies ship in the binary to EVERY consumer project but are authored for a codescout dev: internal `src/…`/`docs/…` paths + tracker IDs (dead-ends for consumers). One real API defect in error-handling.md (`RecoverableError::new(m).with_hint(...)` shown chainable — actually `with_hint/with_warning/with_must_follow` are constructors taking `(message, guidance)`; only `.with_extra` chains; `types.rs:247-272`). DEEPER: librarian.md's load-bearing tracker-access rule rides the V2 auto-inject, which fires only AFTER the first `artifact` call — too late to govern the raw-vs-artifact decision it exists for.
**Move:** (1) fix the error-handling API line; (2) cut ALL codescout-internal refs across 8 guides (agent-agnostic); (3) decide librarian.md rules by behavioral eval (delivery × content), not inspection; (4) promote the one-line tracker-access rule to `server_instructions` (upfront) — auto-inject surfaces it too late.
**Prediction:** ref-cuts behaviorally inert; tracker-access rule load-bearing; augmentation prose substrate-backstopped by tool descriptions; production auto-inject fails to bootstrap tracker-access (model raw-reads first).
**Confidence:** high (prompt-tdd anthropic-mcp adapter, sonnet, subscription, N=10/arm, pass_threshold=1.0, trace-bound)
**Outcome:** **HELD on all four.** Shipped: error-handling fix + agent-agnostic ref-cuts (−1,976 B across 8 guides, invariant tests green) + librarian.md augmentation-section merge. Tracker-access eval matrix (N=10): upfront-full 10/10 · upfront-slim(1 line) 10/10 · production-auto-inject FAIL · absent RED → **load-bearing but MIS-SURFACED** (traces: 8/10 raw-read via native Read before any artifact call, auto-inject never fired). Augmentation-edit: guide-present 10/10 · ablate NO POWER (model used artifact_augment/append_entry unprompted) → **decoration**, merged. Reusable suite: `../prompt-engineering/scenarios/librarian-guide/`. **Follow-up CLOSED — verified shipped 2026-09-09 at `src/prompts/source.md:15`, Iron Law 5: `` `edit_file` on markdown → heading+action (managed → doc) ``.** The 1-line tracker-access rule now rides `server_instructions`, which is always loaded, rather than the V2 auto-inject that fires only AFTER the first `artifact` call — too late to govern the raw-vs-artifact decision it exists for. `arm-final` (`prompt-engineering:scenarios/librarian-guide/arm-final.yaml`) was the shipped-string test of exactly that rebuild: no `prompts:` block, the new `server_instructions` delivered by the MCP server at init, i.e. the production channel that `arm-prod` had FAILED. This row read `OPEN follow-up` for two months after the fix landed.

## A-12 — get_guide bodies: agent-agnostic cut + one API fix shipped; two librarian.md rules settled by a delivery×content eval

**Date:** 2026-07-07. **Artifact:** all 9 `src/prompts/guides/*.md` + the `librarian.md` auto-inject surface. Structured row: Index (`params.audits` A-12).

**Shipped (verified).** Fixed error-handling.md's non-compiling API line (`with_hint`/`with_warning`/`with_must_follow` are constructors taking `(message, guidance)`; only `.with_extra` chains — `types.rs:247-272`). Cut all codescout-internal `src/…`/`docs/…` paths + tracker IDs across 8 guides (agent-agnostic — they ship in the binary to every consumer project). −1,976 B; invariant + description-budget (300-char) tests green. symbol-navigation untouched (no gap — Self-Trap 1 avoided).

**The eval** (prompt-tdd `anthropic-mcp` adapter, sonnet, subscription, N=10/arm, `pass_threshold=1.0`, trace-bound). Two behaviors, opposite verdicts:

- **Tracker-access** ("use `artifact(find)`, never raw-read `docs/trackers/`"): **load-bearing AND mis-surfaced.** Matrix (delivery × content): upfront-full **10/10** · upfront-slim (1 line) **10/10** · production auto-inject **FAIL** · absent **RED**. Traces: without an upfront rule the model raw-reads via native `Read` FIRST — 8/10 never call `artifact` (the V2 auto-inject never fires), 2/10 fire it uselessly late. The load-bearing rule never reaches the decision it governs.
- **Augmentation-edit** ("managed-writes, not native-edit"): **decoration.** guide-present **10/10** · ablate **NO POWER** (the model used `artifact_augment`/`append_entry` unprompted — carried by the tool descriptions + the `librarian_guard`). Merged the two augmentation sections in `librarian.md`; re-verified **10/10** on the shipped merged string.

**Follow-up SHIPPED (eval-driven):** promoted the tracker-access rule to `server_instructions` (direct quickref line) + a general meta-rule ("call get_guide(topic) FIRST before deeper work", folded into Deeper guidance) + kept the auto-inject as a ledger-deduped fallback (belt-and-suspenders). Production-channel A/B (rebuilt binary, MCP-init delivery): old server_instructions ~2/10 → new **9/10**; cap green (≤2200), snapshot regenerated, no tool-drift. Meta-rule generality confirmed on a 2nd domain (progressive-disclosure 8/10 fetched the right guide; fetch-compliance refutes F-3's 1.3% for a DIRECT rule). Residual 1/10 native-Read slip is caught by the companion hard-deny in real production (eval env is plugin-free = worst case). Discoverability fix, not content (converges with [[2026-11-25-a-10-channel-is-inert-over-distance-too-a-once-fetched:A-10]]).

**Reusable asset:** `../prompt-engineering/scenarios/librarian-guide/` (arm-a full · arm-slim 1-line · arm-prod production-auto-inject · arm-aug augmentation; per-arm binaries + system-prompt delivery + `--ablate` control). Re-runs on any future guide edit.

**Eval-craft (bound this session):** (1) the guide auto-inject fires post-first-`artifact`-call, so it cannot bootstrap a first-decision behavior — deliver via system prompt to isolate *content*, use the production binary to test *surfacing*; (2) MCP tool names in the CLI transcript are `mcp__codescout__*`, not bare (the `mcp-apply-supersedes` bare-name assertion works only on the raw-SDK path); (3) a mid-session self-correction: "blocked on `ANTHROPIC_API_KEY`" was WRONG — prompt-tdd defaults to subscription (`via_subscription=true`, strips the key). **Confidence:** high.
