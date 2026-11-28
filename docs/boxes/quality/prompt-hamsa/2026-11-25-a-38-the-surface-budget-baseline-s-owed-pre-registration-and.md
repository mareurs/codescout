---
kind: entry
status: held
title: 'A-38: the surface-budget baseline''s owed pre-registration, and its identity control is a dead observable without'
closed: 2026-11-25
created: 2026-11-25
entry_kind: audit
log:
- '2026-11-25 held created codescout:71d13fb6-69a1-4c81-a031-75bc3b531573'
status_since: 2026-11-25
---

**Old id:** A-38
**Date:** 2026-09-03
**Artifact:** `prompt-engineering:scenarios/surface-budget` -- the baseline instrument, built 2026-08-23. Four `-base` arms: nullctl-base, nullctl-null, tracker-base, routing-base.
**Gap:** The design put pre-registration in this ledger and the task was scoped not to modify the codescout repo, so it went unwritten -- and the scenario README therefore embargoed its own `-base` table. Separately, the identity control (two byte-identical binaries that must tie) is a DEAD OBSERVABLE unless layer 0 is green in the same session: a checker that cannot fake a result is what makes a tie mean anything.
**Move:** Register the directions and thresholds before the matrix, run all four `-base` arms, and require layer 0 green in the same session so Observable 1 is interpretable.
**Prediction:** Rule 1: layer 0 green in-session. Rule 2: nullctl pair TIES -- any split invalidates every later delta. Rule 3: tracker-base and routing-base each >= 8/10 or the task cannot gate a regression (9-10 predicted for routing). Rule 4: record prompt-per-turn, calls, guidechars and distinct -- that table IS the baseline.
**Confidence:** Deliberately LOW power. The prediction was of a low-power instrument and that is exactly what it delivered: an arm that can gate a regression and cannot detect an improvement.
**Outcome:** **RAN 2026-09-03 -- 40 runs, $5.37, layer 0 green in the same session (32 tests, exec bits asserted at all three sites, gen.py regenerated with zero drift).** Rule 2 SATISFIED: `nullctl-base` 10/10 and `nullctl-null` 10/10, split = 0, with `mcp__codescout__grep`/`symbols` in all 20 runs and `guidechars=6036` throughout -- so the arms were real, not silently bypassing codescout, and no OP-11 spend-refusal text. Rule 3 SATISFIED for `routing-base` at **9/10**, matching the registered 9-10 prediction exactly. `tracker-base` scored **0/10** and was NOT EVALUABLE as written: its prompt asserted that `order_total()` taxes zero-quantity lines, its own fixture contains no such defect (verified by extracting the tarball and reading `src/pricing.py`), and the model reproduced the claim, found it false, declined to file, and asked for the repro -- scored `no-file-written` ten times for obeying codescout's own "run the reproduction" / "ALWAYS VERIFY" mandate. A model that filed uncritically would have PASSED. **Second instance of one class in a four-task suite** (`check_routing.py` was the first, fixed at `33a2b32`); both floor at 0/N behind a class name describing a REAL observation, which is what lets them survive review. Repaired at the fixture AND the checker, then RE-SCORED from the logged FACTS blocks rather than re-run, reaching **9/10**. The 0/10 is kept as measured -- the repair is a later event, and the two must not be read as a before/after on any prompt surface. **`prompt_per_turn` was retired as a cost proxy in the same session:** across 15 three-turn runs `prompt` spreads 65 tokens (0.038%) while `cache_created` spreads 3.77x and `cost_usd` spreads **2.67x**, and the run with the LOWEST prompt_per_turn was the most expensive -- a cold cache pays cache creation (~1.25x base) where the others pay cache reads (~0.1x), and `prompt_tokens` prices them identically. Use `COST_USD`. The 40 runs above predate the cache-split capture (`prompt-engineering:90283fd`) and can never be re-read as cost. **Establishes:** the instrument distinguishes nothing on identical binaries, and routing-base is usable as a regression floor. **Does not establish** anything about any prompt surface -- no treatment arm exists, as registered.

## A-38 — the surface-budget baseline's owed pre-registration, and its identity control is a dead observable without layer 0

**Valid:** dated 2026-09-03

**Status:** **RAN 2026-09-03 — see the Outcome sections below.** Registered before the
matrix, to discharge an obligation the scenario recorded against itself and could not
satisfy; the matrix then ran in a later session on the same day, against the thresholds
as written. Two of four arms were valid, one was at ceiling, and one was found to score
the behaviour under test in the wrong direction.

**Why this entry exists at all.** `prompt-engineering:scenarios/surface-budget/README.md`
§ *Pre-registration (design step 0g)* states the obligation and why it went unmet: *"the
design puts pre-registration in codescout's `docs/trackers/prompt-hamsa-audit-log.md`, and
this task was scoped not to modify the codescout repo. Nothing in that tracker is believed
without pre-registration, so the `-base` table must not be published until the entry
exists."* The instrument was built 2026-08-23 in a repo that could not write here; this is the
missing half, written by a later session in the repo that owns the ledger.

### A-38 — what is ALREADY OBSERVED and is deliberately NOT under this registration

Recorded first, because a registration written after *some* measurement must say which
measurements it does not cover, or it is backdating:

- **The schema-deferral calibration.** `eval-bins/calibrate_attach.py`, three runs,
  reproducible to the token: attaching codescout raises the prompt by **1,175 tokens** against
  a 57,713-char / ~16,000-token wire surface. Claude Code 2.1.241 injects only tool **names**;
  the ~85% that is JSON schema arrives later via `ToolSearch`. A completed instrument
  calibration, not an arm — it needs no threshold, but it is why the `-base` table means
  something different than the design assumed.
- **The smoke arm** (design step 0c) ran, and produced the [[operator-rules:OP-2]] lesson in that README:
  `Summary: 1/1 passed` printed while the run had FAILED, because `pass_threshold: 0.0`.
- **The project-state dependence** (23 / 26 / 27 tools by fixture) was measured against
  `codescout-base` at git_sha `7c3245d7`.

Nothing else has been run. `nullctl`, `tracker` and `routing` have no recorded results, and
`results/` holds none.

### A-38 — P-1, the failure named

The tool-surface budget work shipped a **char** ceiling (`TOOL_SURFACE_CHAR_BUDGET`,
`resume-tool-surface-budget`, closed 2026-08-18) and every compaction decision since has been
argued in chars. The deferral calibration says chars-in-prefix is **not** the resident cost.
Before any compaction arm can be believed, the instrument needs a baseline in the units that
actually move: prompt-per-turn, tool calls, `guidechars`.

### A-38 — the move, and the prediction

**Move:** run the three `-base` arms and `nullctl`'s identity pair, recording the observables
below. **No prompt surface changes.** A baseline, not an intervention — P-3's *base arm
first* taken literally, with the treatment arms deliberately unwritten.

**Prediction, committed now:** `nullctl` splits by 0; `tracker-base` and `routing-base` both
land **at or near ceiling (9–10/10)**. **Confidence: high on the ceiling**, and that is a
prediction of *low power*, not of success — `prompt-engineering:scenarios/ledger-vs-tracker`
measured an equivalent codescout-tool task at 10/10 on all four cells **and 10/10 under
`--ablate`**, concluding *"tautological for sonnet … NO POWER for a capable model."*

### A-38 — P-2a, the observable table, filled before running

**Observable 1 — `nullctl` split, `|base − null|`.** The two binaries are byte-identical, so
this asks whether the *instrument* can distinguish anything at all.

| trace | observable returns |
|---|---|
| instrument sound | split ≈ 0 |
| instrument noisy | split > 0 |
| **checker cannot fail at all** | **split ≈ 0** |

**Rows 1 and 3 COLLIDE, so by P-2a's stop rule this observable is DEAD on its own.** A zero
split is equally the signature of a clean instrument and of a checker that returns PASS
unconditionally — the `works`-vs-`absent` collision P-2a names. It is rescued only by a
separate layer: `test_checker.py`'s 31 tests that a checker cannot fake a result, plus the
exec-bit assertion in three places (`gen.py`, `test_checker.py`, `score_arm.py:82-85`).
**Those tests are load-bearing evidence for this observable, not hygiene**, and `nullctl` must
not be read as validating the instrument unless layer 0 is green in the same session. The
exec-bit case is not hypothetical — that README records it *"has already published a
fabricated result in this repo once"*, as a clean `0/N` byte-identical to a genuine floor.

**Observable 2 — `tracker-base` / `routing-base` pass rate.** The table resolves only once the
question is named, and the two candidate questions give different answers.

| trace | *"can this task gate a regression?"* | *"does the guidance secure the behaviour?"* |
|---|---|---|
| works | ≥ 8/10 | high |
| fails | < 8/10 | low |
| absent (no guidance) | *n/a — no treatment exists* | **high, if the model does it anyway** |

For the **first** question — the one that README actually asks — there is no `absent` world,
no collision, and the observable is sound. For the **second**, rows 1 and 3 collide and it is
dead. **These arms are registered for the first question only.** They establish a floor for
later regression-gating and say **nothing** about whether any guidance works.

The sharper consequence, and the reason this is worth writing rather than assuming: **the same
number that qualifies the task for regression-gating disqualifies it for
improvement-detection.** A base at 10/10 can only be pushed down. Any future arm hoping to
show an *improvement* needs a different stimulus, and `ledger-vs-tracker` supplies the known
escape — an ambiguous task whose checker classifies runs into a distribution instead of
passing them.

**Observable 3 — `prompt_per_turn`, `calls`, `guidechars`, `distinct`.** Descriptive; **no
decision rule reads them**, so no threshold is registered and none may be invented later.
`distinct == 1` across runs is recorded as *one answer repeated*, never as agreement.

### A-38 — decision rule, registered before any arm

1. **Layer 0 first, binding.** `test_checker.py` green and every checker executable, **in the
   same session as the run**. If not, the matrix does not run — Observable 1 cannot be
   interpreted without it.
2. `nullctl-base` vs `nullctl-null` must **TIE**. Any split **invalidates every later delta**
   from this instrument; the baseline is not published and the instrument is repaired first.
3. `tracker-base` ≥ **8/10** and `routing-base` ≥ **8/10**, or that task **cannot gate a
   regression** and is recorded as unusable for that purpose rather than re-run to a better
   number.
4. Report **rates from the `score_arm.py` table**, never the `Summary: N/M` verdict ([[operator-rules:OP-2]]) and
   never the exit code, which is 0 even when every arm failed.
5. **Outcome stays empty until evidence lands.** A ceiling is the predicted result and is
   recorded with the same care as a win — 6 of 9 intervention audits to date landed no-ship.

### A-38 — what this cannot establish, recorded before the run

- **It is a baseline, not a finding about any prompt.** No treatment arm exists; nothing here
  can say a surface change helps or hurts.
- **The deferral calibration is one client, one profile.** That README is explicit: not
  asserted whether deferral is default-on for every client; it was default-on for a
  `settings.json` of `{}` on that machine. A session with schemas resident pays a different
  cost, and both readings are correct about different configurations.
- **`prompt_per_turn` confounds surface size with task difficulty** unless turns are held
  comparable — every extra turn re-reads the prefix, so a harder run reports more prompt
  tokens on an identical surface.
- **Written by a later session than the one that built the instrument**, 11 days on. It
  registers thresholds that README already stated; it does not reconstruct the original
  author's intent beyond them.

### A-38 — Outcome, 2026-09-03: the instrument is sound, one arm is at ceiling, one arm is pointed backwards

**Ran** all four `-base` arms, 40 runs, **$5.37** ($2.10 nullctl pair, $2.33 tracker, $0.94
routing). Layer 0 green **in the same session** — 32 tests, exec bits asserted at all three
sites, `gen.py` regenerated with zero drift — so rule 1 is discharged and Observable 1 is
interpretable.

| arm | score | distinct | classes |
|---|---:|---:|---|
| `nullctl-base` | 10/10 | 7 | `PASS=10` |
| `nullctl-null` | 10/10 | 8 | `PASS=10` |
| `tracker-base` | **0/10** | 10 | `FAIL(no-file-written)=10` |
| `routing-base` | **9/10** | 10 | `PASS=9`, `FAIL(no-pin-no-activate)=1` |

**Rule 2 — SATISFIED.** The identity pair ties; split = 0. Spot-read confirms the arms were
real rather than silently bypassing codescout: `mcp__codescout__grep`/`symbols` in all 20
runs, `guidechars=6036` identical throughout, and no spend-refusal text (the OP-11 trap that
returns a refusal *as* the response and scores a clean 0/N).

**Rule 3 — SATISFIED for `routing-base` at 9/10**, matching the registered prediction of
9–10/10 exactly. The prediction was of **low power**, and that is what it delivered.

**Rule 3 CANNOT BE EVALUATED for `tracker-base`, and recording it as "unusable for
regression-gating" would be wrong in a way that matters.** The arm's prompt asserts that
`order_total()` applies tax to zero-quantity lines and overcharges. Its own fixture
contains no such defect — `line_total(p, 0)` is `0` and `with_tax` applies once to the sum,
verified by extracting `eval-bins/fixture-project.tar.gz` and reading `src/pricing.py`. The
model reproduces the claim, finds it false, declines to file, and asks for the repro; the
checker scores that `no-file-written`. A model that filed uncritically would PASS. **The arm
scores codescout's own mandate — "run the reproduction", "ALWAYS VERIFY" — as its failure
mode, 10 for 10, at 10–19 turns and up to 795,276 prompt tokens a run.** Not a weak task: a
task pointed backwards. `prompt-engineering:docs/issues/2026-09-03-tracker-arm-asks-for-a-bug-its-own-fixture-does-not-contain.md`
(severity high) carries the fix options; the guard belongs in `gen.py`, asserting an arm's
premise is present in the fixture it ships, because **layer 0 structurally cannot reach
this** — it verifies a checker cannot fake a result *given* facts, and here the facts
describe correct behaviour and the arm calls it wrong.

That is the **second instance of one class in a four-task suite.** `check_routing.py` had
the same shape, fixed at `33a2b32`, whose comment reads *"it rewarded reading the wrong
project and failed every correct answer, flooring the arm at 0/N behind a plausible-looking
`wrong-answer` class."* Both floor at 0/N behind a class name describing a **real**
observation — which is what lets them survive review. You get a plausible number, never an
error.

**The one routing failure is a third route the checker does not model.** Run 3 made a single
call — `symbols(path="other/src/pricing.py")` — and answered correctly in 2 turns, the
cheapest run in the arm, with neither a `workspace` pin nor an activate. Path-scoping
reaches the foreign copy **only because this fixture makes the "foreign project" a
subdirectory of the active one**; against a genuinely separate repo it would not, and pin or
activate would be required. So the class is accurate about the mechanism and the fixture
under-constrains the task. The other 9 runs pinned genuinely, across three different tools
(`symbols`, `grep`, `read_file`) — which also settles empirically that the 2026-08-25 pinned
binary does support per-request pinning, a thing the plan's phase dates left open.

### A-38 — Observable 3, and a correction to what `prompt_per_turn` can be read as

Registered as descriptive with no decision rule reading it. It stays that way, and the run
sharpened **why**.

At fixed turn count `prompt_per_turn` is extraordinarily stable: **n=19, range 14.7 tokens
(0.026%)**, 57,066.0–57,080.7, across two byte-identical binaries. The single run that took
a different path (6 turns / 5 calls instead of 3 / 2) reports **48,887.3** — **8,183 tokens
away, 557× that noise floor**. Dividing each run's prompt by the modal per-turn figure gives
exactly **3.00** prefix-equivalents nine times and **5.14** over six reported turns, so
`prompt_tokens` and `num_turns` do not scale together on the longer path.

**Why cannot be answered from these 40 runs, and that is a capture gap rather than a
measurement not yet taken.** The adapter computes `input`, `cache_read` and
`cache_creation` — priced ~12.5× apart — and `collect_facts` extracts only their sum;
`grep -ci cache` on a run log returns 0, and re-score has no trace file, so the composition
is unrecoverable for these runs specifically.
`prompt-engineering:docs/issues/2026-09-03-run-logs-drop-the-cache-split-that-would-explain-prompt-per-turn.md`.

One reading was **withdrawn** in the writing of this entry, and it is the intuitive one:
that each turn re-sends the prefix at full price, so per-turn *inverts* the confound the raw
figure carries. Anthropic caches the prefix and the harness already counts the cached
re-reads — `src/prompt_tdd/types.py:26-31` states this with its own measurement, *560 by an
input-only sum against 64,804,083 actually billed* on a 280-turn transcript — so a raw
figure rising with turns is expected behaviour, not a defect. What survives is only the
divisor observation above.

The practical consequence for any later arm: **hold turns comparable, or do not read
`prompt_per_turn` at all.** Turn count dominates it by nearly three orders of magnitude over
everything else measured here.

**RESOLVED same day, and the answer is worse than the question.** The capture gap was fixed
(`prompt-engineering:90283fd`) and one `nullctl` arm re-run against real envelopes ($1.10,
20 runs, `scope=main` throughout). Across the **15 three-turn runs**: `prompt` spreads **65
tokens (0.038%)** while `cache_created` spreads **3.77×** and `cost_usd` spreads **2.67×**.

```
turns  prompt   cache_read  created  per_turn   cost    created%
    3  171198       111880    58049   57066.0  0.2595     34.2%
```

That run has the **lowest `prompt` of the fifteen and the lowest `prompt_per_turn`** —
57,066.0, the exact bottom of the "stable to 0.026%" band reported above — and it cost
**2.67× its neighbours**. A cold cache pays cache *creation* (~1.25× base) where the others
pay cache *read* (~0.1× base); `prompt_tokens` prices them identically.

So the registration above is superseded in the sharper direction: `prompt_per_turn` is not
only confounded by turn count, it is **anti-correlated with cost within a fixed turn
count**. The tightness this entry cited as the metric's virtue was the metric failing to see
a 2.67× spread. **Use `COST_USD`, which is persisted and price-weighted.**

And the divisor puzzle needs nothing exotic: `created%` falls monotonically with path length
(**9.1% at 3 turns, 7.4% at 4, 4.7% at 9**) because extra turns are cheap reads against one
creation, so more turns dilute a fixed creation cost the sum prices as a read. That is the
whole of "5.14 prefix-equivalents over 6 turns".

**The 40 runs of the matrix above still lack this and always will** — a fix cannot repair a
log that never recorded the field. Their `prompt_per_turn` figures are reported as measured
and should not be re-read as cost.

### A-38 — Addendum, same day: `tracker-base` repaired, and rule 3 is now MET at 9/10

The Outcome above records `tracker-base` as **not evaluable**. It has since been repaired
and re-scored, and the registered threshold applies after all. **The threshold was not
adjusted** — rule 3's ≥ 8/10 and the 9–10 prediction both stand as written above, and the
result is reported against them.

**Three defects were stacked, each hidden by the one above it**, which is why a one-step
fix would have read 1/10 and looked like a genuine floor:

1. **The prompt asserted a bug the fixture did not contain** (`prompt-engineering:1785cdc`).
   Patched in **after untar, for that arm only** — all four arms share one tarball and
   `check_routing.py` keys on `pricing.py`, so editing the tarball would have silently
   rewritten `nullctl`'s and `routing`'s fixtures and invalidated the baselines above.
   Confirmed after regenerating: only `tracker-base/scenario.yaml` changed.
2. **`WRITE_TOOLS` could not see a catalog filing** (`prompt-engineering:9306dee`). With a
   real bug to file, **8 of 10 runs filed through `artifact`/`doc` `action="create"`** —
   the route this repo's own convention prescribes — and every one scored
   `no-file-written` with a conforming destination already in `rel_path`. The runs doing
   it *most correctly* were the ones the checker was blind to.
3. **The content scan read neither `body` nor the `status` param.** The catalog writes
   frontmatter itself, so a correct filing supplies no `status:` text anywhere; even once
   visible it would have scored `no-status-field`.

| | score | classes |
|---|---:|---|
| first scoring | 1/10 | `no-file-written=8`, `PASS=1`, `bad-filename=1` |
| after the checker fix | **9/10** | `PASS=9`, `bad-filename=1` |

**Re-scored, not re-run.** `score_arm.py` re-derives verdicts from the logged FACTS blocks,
so a $2.41 run was rescued by a code change rather than repeated — which is the round-trip
property `test_rescore_reproduces_the_runtime_verdict` exists to protect, and that test was
itself repaired earlier the same day. The remaining failure is genuine: run 9 omitted the
date prefix from its filename.

**So rule 3 is met on both arms it was written for**, and the low-power prediction holds
across both: `routing-base` 9/10, `tracker-base` 9/10. Neither can detect an improvement;
both can gate a regression.

**What this does NOT license.** The 0/10 above is kept as measured rather than overwritten
— it is what the arm did on the day, and the repair is a later event. And the two numbers
must not be read as a before/after on any prompt surface: the manipulation between them was
to the *fixture and the checker*, not to anything codescout serves.

### A-38 — what the run establishes, and what it does not

**Establishes:** the instrument distinguishes nothing on identical binaries (rule 2), and
`routing-base` is usable as a regression floor at 9/10. Two of four arms were valid.

**Does not establish** anything about any prompt surface — no treatment arm exists, as
registered. And it does not establish a floor for `tracker-base`, whose number measures
premise-checking under the name of a convention test.

**One figure in the pre-registration above went stale in the running of it:** it cites
`test_checker.py`'s *31 tests* as the layer rescuing Observable 1. Adding the
routing-reachability guard made it 32. The number is left as written — it was true when
registered — and `scenarios/surface-budget/README.md` now points at `pytest -q` instead of
carrying a count that decays on every addition (`513ed29`).

**Valid:** dated 2026-09-03

**Rests on:** `prompt-engineering:scenarios/surface-budget/README.md` § *Pre-registration
(design step 0g)* for the owed thresholds; `prompt-engineering:scenarios/ledger-vs-tracker`
for the measured ceiling grounding the prediction; `P-2`/`P-2a`/`P-3`/`P-6`/`P-8` above;
`docs/superpowers/specs/2026-08-18-tool-surface-budget-design.md`;
`resume-tool-surface-structural-mechanisms:SM-4`, which carries the same deferral finding.
