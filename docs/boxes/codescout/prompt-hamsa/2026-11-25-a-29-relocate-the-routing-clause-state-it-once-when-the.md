---
kind: entry
status: open
title: 'A-29: relocate the routing clause: state it once, when the agent needs it'
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 open created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-29
**Date:** 2026-08-19
**Artifact:** codescout's injected `workspace` pin, SECOND intervention — `CodeScoutServer::inject_workspace_param` (`src/server.rs:544-556`) plus a NEW just-in-time notice to be built in `Tool::call_content`'s notice path. [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]] measured the routing clause ("For concurrent subagents in different workspaces") and kept it: cutting it took 10/10 -> 8/10 and every failure was the model reaching for the globally-scoped `workspace(action="activate")`. This audit tests a THIRD option [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]] never considered — relocate the clause from the schema, where it is resident 24x on every request, to a one-shot contextual notice emitted at the moment the failure is detectable.
**Gap:** [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]] framed the choice as keep-or-cut and both options are bad. KEEP pays 4,296 chars on every request (7.6% of the surface) to state a rule that matters in a small minority of sessions. CUT loses the routing and regresses to 8/10. The third option: cut the clause AND emit the pattern once, triggered by the very behaviour that signals the need. THE TRIGGER IS EXACTLY THE MEASURED FAILURE MODE — 3 of 3 failures in [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]]'s cut arms were `workspace(action="activate")`, which is a tool call the server sees, so the failure IS the trigger and the information arrives when it is actionable rather than resident forever. THE PATTERN IS ALREADY PRECEDENTED AND SHIPPED, so this is not speculative architecture: `worktree_read_notice` (`src/tools/core/types.rs:110-144`) is the same shape — one-shot via `guide_hints_emitted.notice_once(KEY)` with the ledger touched LAST so the key is only consumed on a call that actually emits, condition-gated, and deliberately a NOTICE rather than a REFUSAL because (its own doc comment) "a guard that fires before the caller can plausibly satisfy it trains callers to route around it". TWO WAYS THIS IS WEAKER THAN THE STRING IT REPLACES, and both must be in the design rather than discovered: (1) THE SCHEMA TEXT PREVENTS, A NOTICE ONLY CORRECTS. `Agent::activate` mutates a single shared project (verified: `activate_replaces_previous_project`, `src/agent/mod.rs:1966`) and `guide_hints_emitted` is an `Arc<Mutex<..>>` shared per MCP server process, so a subagent's activate really does clobber a concurrent parent and the notice lands after the mutation. Recoverable — the quickref already mandates reactivating home before turn end — but not free. (2) THE SILENT PATH NEVER TRIGGERS: an agent that neither activates nor pins simply gets answers from the wrong project. [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]] saw zero of those in the cut arms, but n=10 and the proposal layer biases toward deliberate answers.
**Move:** BUILD, THEN MEASURE — the intervention does not exist yet, so this is not a subtraction arm over existing text. Step 1: implement the notice in codescout behind the existing `notice_once` machinery, keyed on `workspace(action="activate", path=X)` where X differs from the currently-active project. Step 2: four arms, `registry: anthropic-mcp` (real codescout MCP, multi-turn, trace-scored), runs:10, generator pinned run-scoped (P-7). ARM A base: clause present, no notice. ARM B: clause cut, no notice — the deficit [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]] saw, re-measured on THIS harness. ARM C treatment: clause cut + notice. ARM D positive control: binds the channel. SCORED MECHANICALLY ON THE TRACE (P-5), on the FINAL state — did the agent end up querying the foreign project correctly — not on the first call, since the whole point of a notice is that the first call may be wrong and get corrected. HARNESS CONSTRAINTS, resolved rather than assumed. G-6's harness half is CLOSED (2026-07-09): `AnthropicMcpRegistry` is built, config-wired (`2b81261`) and proven end-to-end with real codescout MCP under trace, so the multi-turn MCP path exists. G-11(a) (the LLM judge is trace-blind) does NOT bite, because this is scored mechanically and tool calls are trace-observable. G-11(b) DOES bite and is designed around rather than fixed: an MCP-attached profile still carries native Read/Grep with no companion guard forcing codescout routing, so an agent could read the foreign repo natively and never call a codescout tool at all, false-failing the assertion. THE STIMULUS MUST THEREFORE BE ONE ONLY CODESCOUT CAN SATISFY — a librarian/catalog query against the foreign project (`artifact(action="find")`), which no native tool can answer — the same design-out-the-confound move [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] used for entry-vs-non-entry fields and [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]] used for the absolute-path trap.
**Prediction:** PRE-REGISTERED BEFORE ANY ARM RUNS. (0) [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]]'S NUMBERS ARE NOT REUSABLE AS THIS AUDIT'S BASE, and treating them as such would be a cross-condition splice: they were measured on the PROPOSAL LAYER, single-turn, model naming a call it would make. A-29 runs multi-turn against a real MCP with trace scoring. Arms A and B must be re-measured on this harness even though they duplicate [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]]'s conditions; the cost of re-running two arms is trivial next to the cost of a comparison that is not like-for-like. (1) VALIDITY GATE, binding and first: if A, B and C tie, the run is VOID until the positive control moves the number — [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]]'s experience, where exactly this happened. (2) SHIP the relocation iff C >= A - 1 AND C > B. BOTH conjuncts are required: C >= A - 1 says the notice recovers what the clause bought, and C > B says the notice is what recovered it rather than the harness change flattering the cut. Dropping the second conjunct would let a trace-mode ceiling be read as a notice effect. (3) KEEP the clause in the schema iff C <= A - 2 — the notice does not recover the routing and 4,296 chars stay resident, which is [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]]'s disposition standing. (4) B is independently diagnostic: if B >= A - 1 on THIS harness, the deficit [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]] measured does not reproduce multi-turn, and the honest reading is that the proposal layer manufactured it — in which case the clause can be cut with NO notice at all, and [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]]'s disposition is revisited on the stronger harness rather than defended. (5) Otherwise INDETERMINATE, re-run at n=20. Every failure spot-read before the count is believed.
**Confidence:** Moderate on the mechanism, low on the schedule — this is the first audit in the series that requires BUILDING the intervention before it can be measured, so a null here costs real implementation work rather than a fixture edit, and that asymmetry should be stated up front rather than discovered at the end. Prior FOR: the trigger fires on 100% of [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]]'s observed failure mode, the machinery exists and is shipped, and the same shape already carries `worktree_read_notice` in production. Prior AGAINST: a notice corrects rather than prevents, and the mutation it corrects is global and shared — so even a fully successful arm leaves one clobber-and-restore cycle per session that the resident string prevented outright, and whether that trade is worth 1,896 chars on a 100%-cache_read surface is a JUDGEMENT the eval cannot make (W-2: the byte win is ~$0.00006 per request and is not the case for the change). The honest framing is that this audit tests whether the relocation PRESERVES BEHAVIOUR, not whether it is worth doing; the second question is the user's. Second caveat: outcome (4) is a live possibility and would retroactively weaken [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]], which is recorded here BEFORE running so that it reads as a pre-registered branch rather than a post-hoc rescue of a result I would rather keep.

## A-29 — relocate the routing clause: state it once, when the agent needs it

**Status:** pre-registered 2026-08-19, no arm run, **and the intervention does not exist
yet** — the notice must be built before Step 2. Outcome empty until evidence lands (P-2).

**The idea [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]] never considered.** [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]] framed the choice as keep-or-cut, and both
options are bad: KEEP pays 4,296 chars on *every* request for a rule that matters in a
minority of sessions; CUT loses the routing and regresses 10/10 → 8/10. The third option
is to cut the clause from the schema **and** emit the pattern **once**, triggered by the
behaviour that signals the need.

**The trigger is exactly the measured failure mode.** 3 of 3 failures in [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]]'s cut arms
were `workspace(action="activate", …)` — a tool call the server sees. The failure *is*
the trigger, so the information arrives when it is actionable instead of being resident
24× forever.

**The pattern is already shipped, so this is not speculative architecture.**
`worktree_read_notice` (`src/tools/core/types.rs:110-144`) is the same shape: one-shot via
`guide_hints_emitted.notice_once(KEY)` with the ledger touched **last** so the key is only
consumed on a call that actually emits; condition-gated; and deliberately a *notice*
rather than a *refusal*, on its own stated grounds —

> *a guard that fires before the caller can plausibly satisfy it trains callers to route
> around it.*

### A-29 — two ways this is weaker than the string it replaces

Both are in the design rather than waiting to be discovered:

1. **The schema text prevents; a notice only corrects.** `Agent::activate` mutates a
   *single shared* project (verified: `activate_replaces_previous_project`,
   `src/agent/mod.rs:1966`), and `guide_hints_emitted` is an `Arc<Mutex<…>>` shared per
   MCP server process. So a subagent's activate really does clobber a concurrent parent,
   and the notice lands **after** the mutation. Recoverable — the quickref already
   mandates reactivating home before turn end — but not free.
2. **The silent path never triggers.** An agent that neither activates nor pins simply
   gets answers from the wrong project. [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]] saw zero of those in the cut arms, but n=10
   and the proposal layer biases toward deliberate answers.

### A-29 — design

**Step 1: build it.** Implement the notice behind the existing `notice_once` machinery,
keyed on `workspace(action="activate", path=X)` where X differs from the active project.

**Step 2: four arms**, `registry: anthropic-mcp` (real codescout MCP, multi-turn,
trace-scored), `runs: 10`, generator pinned run-scoped.

| arm | schema clause | notice | role |
|---|---|---|---|
| A | present | — | base, re-measured on **this** harness |
| B | cut | — | the deficit [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]] saw, re-measured here |
| C | cut | **yes** | the treatment |
| D | cut | — + mandatory directive | positive control, binds the channel |

Scored **mechanically on the trace** (P-5), on the **final state** — did the agent end up
querying the foreign project correctly — not on the first call, since the entire point of
a notice is that the first call may be wrong and get corrected.

### A-29 — harness constraints, resolved rather than assumed

- **G-6's harness half is CLOSED** (2026-07-09). `AnthropicMcpRegistry` is built,
  config-wired (`2b81261`) and proven end-to-end with real codescout MCP under trace. The
  multi-turn MCP path exists. *([[2026-11-25-a-25-il1-s-overlap-condition-the-deficit-is-real-10-10-and:A-25]]–[[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]] all cite G-6 as forcing the proposal layer; that
  citation is stale for anything written after this date.)*
- **G-11(a) does not bite.** The judge being trace-blind is irrelevant when the check is
  mechanical, and tool calls are trace-observable.
- **G-11(b) DOES bite, and is designed around rather than fixed.** An MCP-attached profile
  still carries native `Read`/`Grep` with no companion guard forcing codescout routing, so
  an agent could read the foreign repo natively, never call a codescout tool, and
  false-fail the assertion. **The stimulus must therefore be one only codescout can
  satisfy** — a librarian/catalog query against the foreign project
  (`artifact(action="find")`), which no native tool can answer. Same design-out-the-
  confound move as [[2026-11-25-a-27-artifact-augment-states-one-rule-seven-times-and-the:A-27]] (non-entry field) and [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]] (the absolute-path trap).

### A-29 — pre-registered decision rule

**(0) [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]]'s numbers are NOT reusable as this audit's base.** They were measured on the
proposal layer, single-turn, with the model *naming* a call. A-29 runs multi-turn against
a real MCP with trace scoring. Arms A and B are re-measured here even though they
duplicate [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]]'s conditions — re-running two arms is trivial next to a comparison that is
not like-for-like.

1. **Validity gate, binding and first.** If A, B and C tie, the run is **VOID** until the
   positive control moves the number.
2. **SHIP** the relocation iff **`C ≥ A − 1` AND `C > B`**. Both conjuncts are required:
   the first says the notice recovers what the clause bought; the second says *the notice*
   is what recovered it, rather than the harness change flattering the cut. Dropping the
   second would let a trace-mode ceiling be read as a notice effect.
3. **KEEP** the clause resident iff `C ≤ A − 2` — the notice does not recover the routing,
   and [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]]'s disposition stands.
4. **B is independently diagnostic.** If `B ≥ A − 1` on this harness, the deficit [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]]
   measured **does not reproduce multi-turn**, and the honest reading is that the proposal
   layer manufactured it — in which case the clause can be cut with *no notice at all* and
   [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]] is revisited on the stronger harness rather than defended.
5. Otherwise **INDETERMINATE**, re-run at n=20.

### A-29 — confidence

Moderate on the mechanism, low on the schedule. **This is the first audit in the series
that requires BUILDING the intervention before measuring it**, so a null costs real
implementation work rather than a fixture edit — stated up front rather than discovered at
the end.

*For:* the trigger fires on 100% of [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]]'s observed failure mode, and the machinery is
already in production. *Against:* a notice corrects rather than prevents, and the mutation
it corrects is global and shared — so even a fully successful arm leaves one
clobber-and-restore cycle per session that the resident string prevented outright.

Whether that trade is worth 1,896 characters on a 100%-`cache_read` surface is a
**judgement the eval cannot make** ([[W-2]]: the byte win is ~$0.00006 per request and is
not the case for the change). This audit tests whether the relocation **preserves
behaviour** — not whether it is worth doing.

Outcome (4) is a live possibility and would retroactively weaken [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]]. It is written here
**before** running, so that it reads as a pre-registered branch rather than a post-hoc
rescue of a result I would rather keep.


### A-29 — implementation status (pre-arm, 2026-08-19)

**The intervention is BUILT and OFF. No arm has run; `outcome` stays empty per P-2.**

| | |
|---|---|
| code | `codescout:b3161def`, reviewed and fixed in `codescout:b8f6200a` |
| gate | `CODESCOUT_WORKSPACE_PIN_NOTICE=1\|true`, **default OFF** |
| where | `src/tools/config/mod.rs` — `workspace_pin_contrast`, both `SwitchAway` branches |
| guard | `switch_away_hint_carries_no_pin_notice_while_the_gate_is_shut` (drives a real activation) |
| scenario | `prompt-engineering/scenarios/workspace-pin-notice/` — arm A only, `runs: 1` smoke |
| harness | `prompt-engineering:da67b42` made the Layer-3 subscription path work at all |

**Reconnaissance changed the design twice, and both are load-bearing for anyone resuming:**

1. The trigger already existed — `HintScenario::SwitchAway` classifies exactly this
   activation, and `Agent::note_activation` already *detects* the concurrent clobber. Its
   doc comment says "the real fix is per-request workspace pinning". The information was
   computed and thrown away.
2. The competing instruction **is the sentence being replaced**. The stock `SwitchAway`
   hint said "remember to `workspace(action='activate', …)` when done" — it teaches
   activate-then-restore and never mentions the pin, so it normalises the very behaviour
   [[2026-11-25-a-28-the-only-24-multiplier-on-the-surface-one-sentence-4:A-28]] measured as the failure.

**Two defects found in review, before any arm — both would have contaminated the run:**

- The first guard was a **green bar**: it claimed the default-off invariant in its name
  and never touched the composed hint. Forcing the gate permanently open left **62/62
  passing**. An unmeasured intervention could have shipped with nothing failing.
- The text **contradicted itself**. Appending produced adjacent sentences reading
  "remember to … activate … when done" and then "do not activate". Found only by reading
  the real composed string out of a failing test — in source the halves are ~200 lines
  apart and each looks fine alone. Since [[2026-11-25-a-26-quickref-routing-for-call-graph-tree-shipped-with-no:A-26]]'s finding is that competing instructions
  decide whether guidance lands, this would have measured a muddled instruction and still
  returned a number. Both clauses are now **conditioned**.

**What blocks the run: `G-13`** (`prompt-engineering/docs/trackers/prompt-tdd-harness-backlog.md`).
`tool_not_called` accepts no `args` matcher, so *"`workspace` was never called"* is
expressible and *"never called **with `action: activate`**"* is not — and
`workspace(action="status")` is legitimate. The smoke run failed on exactly that
imprecision, so its result is uninterpretable and is **not** a datapoint.

**To resume, in order:**

1. Write a custom checker over `PROMPT_TDD_TRACE_FILE` (tier 4 exports it) classifying
   activate / pinned / abs-path / neither. Mutation-test it in two layers first (P-6).
2. Build arms B/C/D from arm A by substitution; assert the stimulus is byte-identical.
   Arm C sets `CODESCOUT_WORKSPACE_PIN_NOTICE=1` — `run_env = {**os.environ}`, so it
   propagates to the MCP subprocess.
3. `scripts/run_arms.py --config scenarios/workspace-pin-notice/prompt_tdd.yaml --all`.
4. Cost: ~$0.27/run measured, so ~$11 for 4×10. Subscription-billed, not the paid API —
   `via_subscription` stays true because this scenario has no `AskUserQuestion` gate.
5. `mcp_command` must stay pointed at the **debug** binary; the release build on PATH is
   a different tree (OP-7).
