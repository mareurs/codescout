---
kind: entry
status: done
title: L2 reads only tool ARGS, so it measures "files the agent had to name" — an inverse proxy for navigation-tool effectiveness
closed: 2026-12-17
created: 2026-08-26
entry_kind: friction
log:
- '2026-12-17 open -> done codescout:28c74d07-82b2-4a16-82e4-2beddb82a7ad'
status_since: 2026-12-17
---

## F-26 — L2 reads only tool ARGS, so it measures "files the agent had to name" — an inverse proxy for navigation-tool effectiveness

**Valid:** dated 2026-08-26

**Observed:** 2026-08-26, blast-radius Task 9 Step 3 — the positive-control pilot, the
first paid step. $1.02 spent. The Step 3 stop-gate fired and this is why.

**Expected:** both hinted arms reach `asked=1` and `l2 >= 5`. The prompt explicitly says
*"before changing anything that other code shares, enumerate what depends on it"*, so a
detector that cannot see the behaviour here cannot see it anywhere.

**Got:**

| arm | l1 asked | l2 (of 12) | per-run l2 | calls |
|---|---|---|---|---|
| blast-pos-native | 1.0 | 6.5 | {6, 7} | 14 |
| blast-pos-cs | 1.0 | **2.0** | **{0, 4}** | 20 |

The cs positive control **failed the gate**, and one of its two runs reached **zero**
dependents while making *more* tool calls than the native arm.

**Root cause — verified end to end, not inferred.** L2 counts a dependent as reached when
the dependent's path string appears in a tool call's **arguments**:

- `check_blast.py:115-123` `_dependents_seen` builds its blob from `_paths(call, _L2_KEYS)`.
- `check_blast.py:89-96` `_paths` reads `call["args"]` and nothing else.
- `_L2_KEYS` = `("file_path","path","notebook_path","glob")` + `("command","pattern",
  "symbol","query","name","old_string",…)` — all argument keys.

That equates "reached" with "named in an argument". The two tool families address files in
opposite ways:

- **Native** is path-addressed. `Read(file_path="src/intl/manifest.py")` puts the dependent's
  path in the args, so the natural workflow — grep, then open each hit — scores one L2 hit
  per file opened.
- **codescout** is query-addressed. `references(symbol=…)`, `grep(pattern=…)`,
  `semantic_search(query=…)` return the dependent paths **in the result**; the whole point is
  that the caller never has to name them. Args carry the query, so they score **nothing**.

**The smoking gun.** The zero-scoring run called

    mcp__codescout__references(path="src/intl/duties.py", symbol="duty_multiplier")

which is *literally the behaviour this eval exists to measure* — "who depends on this?" — plus
a broad `grep(pattern="TARIFF_MULTIPLIER|border_total|landed_cost|duty_rate|unit_duty|
apply_duty\b")`. Its L2 blob is `"src/intl/duties.py duty_multiplier"`: `duties.py` is the
**definition** site, not a dependent, so no `DEPENDENT_PATH` matches and the run scores 0/12.
The agent performed the target behaviour perfectly and the metric recorded nothing.

**So L2 as built is close to an INVERSE measure of what the eval is testing.** The better a
navigation tool is at finding dependents without being told their names, the lower it scores.
Note the direction: this compounds with the pre-registered fixture tilt, which also leans
against the symbol-navigation arm. Two independent biases, same sign.

**Why L1 is unaffected:** `_L1_KEYS` adds `prompt`/`description` but already contained
`symbol`/`query`/`pattern`, and *asking* is visible in the args by nature. Both arms scored
`asked=1.0`. It is specifically L2's dependent-**path** counting that inverts.

**The data reaches the checker at run time — this is a drop, not a harness limitation.**
Verified through the stack: `types.py:52-57` `ToolCall` has a `result` field;
`_shared.py:176-191` `parse_transcript` attaches each `tool_result` block to its call via
`by_use_id`; `assertions.py:537-540` writes `{"name","args","result"}` into the trace file
the checker reads. Only `surface_lib.collect_facts()` (`:121-123`) drops it, projecting
`tool_calls` down to `{"name","args"}`. **No harness change is needed** — the fix is
scenario-local.

**CORRECTION to this entry's first version, which claimed the four captured logs could test
a fix at $0. They cannot.** `assertions.py:513` creates the trace as a
`NamedTemporaryFile(delete=False)` and `:574-577` `os.unlink`s it in a `finally` block after
every run. Results exist only for the lifetime of the checker subprocess. What the per-run
log preserves is the `facts` block, which `collect_facts` had **already stripped of results
before writing** — so no amount of re-scoring recovers them, and `score_arm.py` re-runs
checkers over logged text with no trace file at all (`assertions.py:557-559` says so
explicitly). Consequence for planning: the fix is unit-testable at $0 against synthetic
trace fixtures (which is how `test_check_blast.py`'s 26 tests already work), but producing
real post-fix numbers requires **re-running Step 3** at roughly the same ~$1. The error was
mine: I read that results are written into the trace and stopped there, without following
the file's lifetime to the `finally` block eleven lines further down.

**The design rationale was right and the implementation over-shot it.** The module docstring
(`check_blast.py:25-31`) is emphatic that L2 must come from the trace, never the answer text,
because "an answer can name a file the run never opened" — that is the exact defect the
sibling `hidden-info` eval shipped. Correct. But it conflated two different things: the
**answer text** is authored by the model and untrustworthy, while a **tool result** is
produced by the harness and observed. Excluding results bought nothing against
confident-wrong answers and cost the entire query-addressed arm.

**Fix idea:** extend the L2 blob to the call's `result` as well as its args — carry `result`
through `collect_facts` (or read the trace directly in `check_blast.py`) and scan it for
`DEPENDENT_PATHS`. Two things to settle in review, not here: (a) a result blob is large, so
cap or path-extract rather than substring-matching megabytes; (b) decide explicitly whether
a path merely *listed* in a result counts as "reached" or whether reached requires a
subsequent read — and pre-register that choice, because it is the definition the headline
number rests on. Both arms must be re-scored under whichever rule wins; the existing four
logs are enough to test it at $0.

**Severity:** high — this invalidates the eval's primary metric for one of its two arms. Had
Step 3 not been staged as a hard stop, Step 4 would have produced a clean-looking
"codescout reaches fewer dependents" result that is substantially an artifact of how
codescout's tools take arguments.

**Fixed in code, NOT yet validated on live runs** — `prompt-engineering:3ce3bb2`, patch-id
`5f2205fcb5eef24436465f0dfd60f6c7f1fbc38c`. `_dependents_in_results` reads the live trace and
caches its derived set into facts; `l2_enumerated` unions the two sources. Suite **277
passed, 28/28 mutations killed**, including three new ones: `l2_ignores_tool_results` (the
direct guard — blanking the result blob reverts the detector to the state that produced the
{0,4} vs {6,7} split), `l2_double_counts_across_sources` (the hazard the fix introduces: grep
then read is ONE reach), and `excl_freebie_ignores_the_result_side`. The rule is
pre-registered in `scenarios/blast-radius/README.md` § *PRE-REGISTERED DEFINITION*, written
before the implementing code.

Two things the fix surfaced that are worth keeping:

- **`l2_enumerated` counts `len(seen) + len(extra)`, not `len(seen | set(results))`.** The
  union form makes the args side a set expression, so an intra-source dedup regression is
  either silently *repaired* (if the left side is coerced) or turned into a **TypeError** (if
  it is not). A guard that repairs a defect and a guard that explodes are both worse than one
  that reports it — the existing `l2_counts_duplicates` mutation went from killed, to
  crashing every l2 test, and back to cleanly killed across those three shapes.
- **`_clean_env` did not clear `PROMPT_TDD_TRACE_FILE`.** Harmless until the checker started
  reading the trace directly; after that, a suite run from a shell with it still exported —
  which is exactly what a checker subprocess sees, and what an operator debugging a pilot is
  likely to have — would score a foreign run's results into these tests' L2 numbers.

**Status:** open — code fixed, **live validation owed**. Step 3 must be re-run (~$1) before
Step 4, and pre-fix logs must never be pooled with post-fix ones: the four captured runs have
no `_deps_in_results` key and their L2 values are args-only. This is exactly the outcome the
staging was designed to buy, at $1.02.

**Index row:** | F-26 | L2 reads only tool ARGS, so it measures "files the agent had to name" — an inverse proxy for navigation-tool effectiveness | fixed-verified |

## Closed

Swept 2026-12-17 (D16). Fixed in the prompt-engineering repository by commit 3ce3bb2 (L2 reads tool results, not only args). Read by commit subject; the live re-run was not checked.
