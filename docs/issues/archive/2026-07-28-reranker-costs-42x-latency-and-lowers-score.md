---
kind: bug
status: fixed
title: 'BUG: the GPU reranker costs ~569 ms/query (1.6x, not the 42x this file originally claimed) without improving the score — fixed by making it opt-in and off by default'
tags:
- retrieval
- reranker
- latency
- benchmark
- measured
closed: 2026-08-07
opened: 2026-07-28
owner: marius
related:
- docs/issues/archive/2026-07-27-reranker-gpu-tei-cuda-oom.md
severity: high
---

# BUG: the GPU reranker costs 42× query latency and *lowers* the benchmark score — strictly worse on both axes

## Summary
> **FIXED 2026-08-07 in `6ce49487` (experiments): `CODESCOUT_RERANK` — the reranker is now opt-in
> and OFF by default.** There was previously no way to turn it off at all; `SearchOpts::new`
> hardcoded `rerank: true` and the only gates were that per-call flag, the lite-stack bool, and an
> empty candidate set. Set `CODESCOUT_RERANK=1` to restore the old behaviour.
>
> **This file's original title was wrong and is corrected above: 1.6x, not 42x.** The reranker's
> absolute marginal cost is ~569 ms per query. What moved was the DENOMINATOR — the 42x was a ratio
> against a pure-dense baseline with sparse disabled, and sparse fusion is itself expensive, so the
> same absolute cost is now a much smaller multiple. A ratio is only as stable as what it divides
> by, and that number survived ten days in a title because nobody re-derived the baseline.
>
> **What the clean A/B established** (same rebuilt index, same binary, same 25-TC suite, arms
> differing in exactly one dimension — which the original four-dimension comparison could not do):
>
> | arm | full /75 | warm median |
> |---|---|---|
> | reranker on | 23 | 1559 ms |
> | reranker off | 26 | 990 ms |
>
> Repeated after the knob shipped: 23 @ 1525 ms opted in, 25 @ 1005 ms by default. Note the off-arm
> scored 26 then 25 while the on-arm was 23 both times — about a point of run-to-run variance, so
> the **direction** is reproducible and the exact 3-point magnitude is not. Nothing in the shipped
> docs states it as precise. The claim made is the one the evidence supports: reranking does not
> measurably improve retrieval on this stack while costing half a second per query.
>
> **Kept as a knob rather than deleted, deliberately.** The cost is serving-runtime specific — the
> same `bge-reranker-v2-m3` weights over TEI measure ~80 ms rather than ~569 ms — so a different
> cross-encoder or protocol may well pay for itself. What is not defensible is choosing for the
> user silently (memory `conventions` § Environment-Agnostic Tuning). `.env.example` and the manual
> both label our figures as ours and point at `scripts/run-tc-benchmark.py`.
>
> Wiring verified live rather than with a mock, which is stronger evidence: default run → the
> reranker container received 2 log lines across 25 queries (nothing); `CODESCOUT_RERANK=1` → 3552.
>
> **Still open, carried forward rather than lost** — see § *An open question worth its own
> investigation*: the measured stages do not sum to the measured whole (~32 ms of retrieval against
> a 990 ms end-to-end), so roughly 950 ms is somewhere other than the retrieval legs and nothing
> here says where. That is a performance question about the MCP/search path, not about the
> reranker, and it should be filed on its own rather than keeping this file open.
>
> **Resume:** N/A for the reranker decision. Master-side SHA owed after the promotion.

> **CORRECTED 2026-07-28 after reading `docs/trackers/archive/retrieval-benchmark.md`.** This bug's
> original framing — "the reranker costs 42× and lowers the score" — is wrong on both halves.
> The tracker's 2026-05-12 history records the *same model* via **TEI** as the champion at
> **37/75 with p50 ~150 ms**. Yesterday I replaced TEI with a Q4_K_M GGUF on llama-server to fix
> a CUDA OOM; that swap is what cost the latency. Correct statement: **the GGUF/llama-server
> reranker costs ~13× the p50 of the TEI one it replaced.** And the −3 score claim is void — my
> arms differ from the champion row in four dimensions (sparse off, boost 3.0, mode=full,
> different reranker server), so they establish nothing about the reranker's value. See the
> 2026-07-28 entry in that tracker. Severity kept `high` for the latency; the score claim is
> withdrawn.

`bge-reranker-v2-m3` was brought up on the `gpu` profile on 2026-07-27 and wired in via
`CODESCOUT_RERANKER_URL`, but its effect on retrieval was never measured. Measured now on the
25-TC suite against the bench fixture: it makes queries **42× slower** (p50 51 ms → 2176 ms)
and **lowers the aggregate score** (35/75 → 32/75). It is strictly worse on both axes on this
hardware. The Phase 6 benchmark had explicitly flagged this as untested — *"Reranker: not
re-evaluated post chunk-tuning. Re-test before committing to it for default."* — and nobody
re-tested it before it became the default.

## Symptom (Effect)

Same collection (`bench_base_`, 24,923 chunks), same binary, same queries, back-to-back runs.
The only difference is whether `CODESCOUT_RERANKER_URL` points at a live reranker or a dead
port (which exercises the documented graceful-degrade path at
`src/retrieval/search.rs:106-110`).

```
                     WITH rerank    WITHOUT rerank
  score            :   32/75          35/75
  p50 latency (ms) :   2175.7          51.3      ← 42.4× faster without
  p95 latency (ms) :   3090.7          60.5

  TCs better without rerank: TC-02, TC-11, TC-12, TC-21, TC-25   (5)
  TCs worse  without rerank: TC-17, TC-22                        (2)
  net score delta          : +3 in favour of NO rerank
```

For scale, the Phase 5.5 matrix recorded **p50 169 ms** for this dense/chunk configuration
without a reranker. Today's no-rerank run at 51 ms is consistent with that (faster hardware
path and a smaller fixture); the 2176 ms with-rerank figure is 13× the historical number.

## Reproduction

```bash
cd /home/marius/work/claude/codescout
set -a && . ./.env.gpu && set +a

# with rerank (as shipped)
CODESCOUT_BINARY=./target/release/codescout \
CODESCOUT_PROJECT_PATH=./.worktrees/bench \
  ./scripts/run-tc-benchmark.sh --collection-prefix bench_base_ --label with-rerank

# without rerank — dead port exercises the graceful-degrade path
CODESCOUT_RERANKER_URL=http://127.0.0.1:1 \
CODESCOUT_BINARY=./target/release/codescout \
CODESCOUT_PROJECT_PATH=./.worktrees/bench \
  ./scripts/run-tc-benchmark.sh --collection-prefix bench_base_ --label no-rerank
```

Requires the `bench_base_` collection populated:
`CODESCOUT_QDRANT_COLLECTION_PREFIX=bench_base_ ./target/release/codescout index --project ./.worktrees/bench --force`
(24,923 chunks, 1239 s.)

## Environment

- codescout `0.15.0`, branch `experiments`, commit `5d3142e0`
- GPU: single GTX 1660 Ti, 6 GiB, hosting **three** models simultaneously — dense
  (llama-server, CodeRankEmbed-Q4_K_M), sparse (TEI SPLADE), reranker (llama-server,
  bge-reranker-v2-m3-Q4_K_M)
- Reranker: `codescout-reranker-gpu`, 340 MiB VRAM, `CODESCOUT_RERANKER_PROTOCOL=llama-server`
- Fixture: `.worktrees/bench`, 809 indexable files (486 md / 254 rs)
- Benchmark: `scripts/run-tc-benchmark.sh`, 25 TCs, `--limit 10`, scored 0-3 per TC
- **CRITICAL CONFOUND — all of this is a DENSE-ONLY stack.** `.env.gpu` carries
  `CODESCOUT_DISABLE_SPARSE=1`, set by a concurrent session on 2026-07-28 (with its own
  measured rationale: SPLADE peaked at ~3.0 GiB of this 6 GiB card, costing -2/75). Both the
  `bench_base_` index and every benchmark run above therefore skipped the sparse leg at index
  *and* query time. So this finding is scoped to **dense + rerank vs dense alone** — which is
  the configuration currently live, and therefore the one that matters — but whether the
  reranker's cost/benefit changes under sparse fusion is **untested**.

  Consistency check that supports the numbers: the concurrent session independently measured
  dense-only at **32/75**, exactly matching the with-rerank score here (their run also had
  `CODESCOUT_RERANKER_URL` set, so it was dense+rerank too). Their fusion arm scored 34/75 —
  meaning **dense-only without rerank (35) beats dense+sparse fusion with rerank (34)** on this
  suite, though those are single runs from different sessions and not a controlled comparison.

## Root cause

Not a defect in the reranker or its wiring — both work correctly. It is a **cost/benefit
failure on this hardware**, with an amplifier nobody accounted for:

`SearchOpts::new` sets `overfetch: limit * 2` (`src/retrieval/search.rs:24`), and
`search_in` reranks **every** overfetched candidate (`:89` collects all candidate contents,
`:91` sends them in one `rerank` call). At the benchmark's `--limit 10` that is **20
query-document pairs per query**, each a full forward pass through a 568M-parameter
XLM-RoBERTa-large cross-encoder — on a card already running two other models. 2176 ms / 20 ≈
**109 ms per pair**, which is a plausible per-pair cost for that model on a saturated Turing
card.

So the latency is not a misconfiguration; it is the designed behaviour meeting hardware that
cannot afford it. The score regression is separate and more interesting: on this corpus the
cross-encoder's reordering is net-negative, demoting correct hits more often than it promotes
them (5 TCs improve without it, 2 degrade).

## Evidence

Raw run artifacts (session scratchpad, not committed):
`bench-baseline.json` / `bench-baseline.log` (with rerank),
`bench-norerank.json` / `bench-norerank.log` (without).

Per-TC latency without rerank was 50-61 ms across all 25 TCs — tight and uniform. With rerank
it ranged 476-3900 ms. The uniformity of the no-rerank numbers rules out the fixture or Qdrant
as the variable.

The `.env.gpu` change that made this the default, and the compose work that brought the
reranker up, are in commit `4036bb9a`; the OOM investigation that preceded it is
`docs/issues/archive/2026-07-27-reranker-gpu-tei-cuda-oom.md` (status `fixed` — the reranker *runs*
correctly, which is what that bug was about).

## Hypotheses tried

1. **Hypothesis:** the 2176 ms is reranker cold-start / model-load, not steady state.
   **Test:** examined per-TC latencies across the run — TC-01 was 1146 ms and later TCs ran
   1279-3900 ms with no downward trend.
   **Verdict:** rejected. There is no warmup curve; the cost is per-query.

2. **Hypothesis:** the score difference is measurement noise.
   **Test:** repeated both configurations 4× each against the same `bench_base_` collection.
   **Verdict:** **REJECTED — the delta is real and has zero variance.**

   ```
   run          rerank score / p50      no-rerank score / p50
   1                32 / 2175.7 ms           35 /  51.3 ms
   2                32 / 2000.9 ms           35 /  56.8 ms
   3                32 / 2025.1 ms           35 /  52.9 ms
   4                32 / 1993.8 ms           35 /  60.5 ms
   ```

   The score is *exactly* 32 vs 35 on every run — which is the expected result on reflection:
   retrieval is deterministic given a fixed index and a fixed query, so the only variance is
   latency (rerank 1994-2176 ms, no-rerank 51-61 ms — 33× to 42×). Nothing about this finding
   is noise-limited.


3. **Hypothesis:** retrieval is deterministic, so the 4-run zero-variance score is solid.
   **Test:** re-ran the identical arm while a background `codescout index` saturated the GPU and
   wrote to Qdrant.
   **Verdict:** **rejected — determinism is conditional on a quiet machine.** The same arm scored
   37 then 35 under load, having scored an identical value four times in a row when idle. Any
   future bench run must first confirm `pgrep -af 'codescout index'` is empty. The loaded-run p50
   figures (4173-4845 ms) were discarded.

4. **Hypothesis:** the reranker itself is too slow for this hardware.
   **Test:** read `docs/trackers/archive/retrieval-benchmark.md`'s 2026-05-12 history.
   **Verdict:** **rejected.** The same model via TEI ran at p50 ~150 ms and was the recommended
   champion at 37/75. The regression is the TEI→llama-server swap, not the reranker. Untried and
   worth doing before abandoning reranking: TEI with `--max-batch-tokens` capped to fit 6 GiB, or
   `bge-reranker-base` on TEI.
## Fix

**Partially applied 2026-07-28: option 1 in `.env.gpu` only — this does NOT change the running
system.** `CODESCOUT_RERANKER_URL` and `CODESCOUT_RERANKER_PROTOCOL` are now commented out
there, with the measurements recorded inline. The `codescout-reranker-gpu` container is left
running so re-enabling is a one-line revert.

**Why it does not take effect, and why that is a second finding:** commenting out a line in
`.env.gpu` cannot unset a variable that is already exported in a process's environment. The
live MCP servers do not read `.env.gpu` at all — they carry their own env, set when Claude Code
launched them. Read from `/proc/<pid>/environ` on the oldest live server (up >1 day):

```
CODESCOUT_EMBEDDER_URL=http://127.0.0.1:48081
CODESCOUT_SPARSE_EMBEDDER_URL=http://127.0.0.1:48084
CODESCOUT_RERANKER_URL=http://127.0.0.1:48083     <- rerank ON
CODESCOUT_RERANKER_PROTOCOL=infinity              <- not the 'llama-server' .env.gpu sets
(no CODESCOUT_DISABLE_SPARSE)                     <- sparse ON
```

So the **live configuration is dense + sparse + rerank**, while the measurements above compare
**dense + rerank (32/75) against dense alone (35/75)**. The live config is a third arm that was
not measured. `PROTOCOL=infinity` vs `llama-server` is harmless — `Protocol::from_env` maps both
to `Protocol::Infinity` — but it is direct evidence that the two env sources drifted
independently, which is the same class as
`docs/issues/archive/2026-07-25-env-copy-flow-stale-model-dir.md`.

**Nothing about the running system changed as a result of this bug file.** Making it take effect
requires restarting the MCP servers (`/mcp`), which is already an outstanding item for unrelated
reasons — 12 of them still run the pre-lock binary from before today's index-lock work.

The options as they stood:

1. **Disable the reranker on this profile** (leave `CODESCOUT_RERANKER_URL` unset in
   `.env.gpu`). Recovers 42× latency and +3 score today. The container can keep running for
   experimentation. This is the option the measurements support.
2. **Shrink what gets reranked.** `overfetch: limit * 2` means rerank cost scales with the
   caller's `limit`. Reranking only the top-5 candidates instead of all 20 would cut the cost
   ~4× while retaining some reordering — but on this evidence the reordering is net-negative,
   so this optimises something that is not earning its keep.
3. **Move the reranker off this GPU** (CPU `bge-reranker-base`, or another card). Only worth
   doing if the score regression turns out to be noise and the reranker actually helps.

Whichever is chosen, `docs/manual/src/concepts/retrieval-stack.md` claims *"~80ms p95"* for
this reranker. Measured p95 is **3091 ms**, 38× that. That figure needs correcting regardless.

## Tests added

None — this is a measurement finding, not a code defect. The reproduction above is the test.
Worth considering: a CI-adjacent smoke check asserting `semantic_search` p50 stays under some
bound on the bench fixture would have caught a 42× regression on the day it landed.

## Workarounds

Unset `CODESCOUT_RERANKER_URL` (or point it at a dead port — `search_in` degrades gracefully
with a `reranker degraded` warning and returns unreranked candidates). No rebuild needed; the
MCP server picks it up on restart.

## Update 2026-08-07 — sparse fusion is LIVE again, so this bug's measurement is out of scope and must be redone

This file's finding (reranker costs 42x query latency and lowers the score) was taken with
`CODESCOUT_DISABLE_SPARSE=1`, and `.env.gpu` flagged the fusion case as UNTESTED with an explicit
instruction to re-measure if sparse came back. It came back on 2026-08-07 (`da5176d5`), so the
instruction has fired. **Do not decide the reranker default from the numbers in this file** — they
describe a pure-dense pipeline that is no longer the shipping one.

**Verified live, not assumed.** After the `/mcp` reconnect, a `semantic_search` produced a matching
`embed_sparse ... Success` entry in `codescout-sparse-amd`'s log at the same second, so the sparse
leg is genuinely in the query path rather than merely un-flagged. Before that call the container had
logged nothing since its 2026-08-03 startup, which is what makes the correlation clean.

**The new baseline the re-measurement starts from — and the number NOT to use:**

| sparse query embed | total | inference |
|---|---|---|
| first call after ~4 days idle | 146.8 ms | 145.4 ms |
| **second call, warm** | **16.8 ms** | **16.4 ms** |

**8.7x.** Recording the first call as the cost of sparse fusion would have overstated it by nearly
an order of magnitude, and it would have fed straight into this bug's central comparison. Third
instance of the same trap in one session — see W-14 in
`docs/trackers/archive/release-promotion-session-log.md`; the other two were the `audit_doc_refs` tally
migrating under a cold LSP and `SymbolMissing` returned by a server that had answered but not yet
indexed.

So the figure to carry into the re-measurement is **~17 ms per query** for the sparse leg, warm,
measured on this host's AMD card with the SPLADE container resident. Against a reranker reported at
42x, that is cheap — which is precisely why the comparison has to be redone rather than inherited:
the denominator moved.

**Method note for whoever runs it.** Discard the first query of any run, and say so in the writeup.
A benchmark that starts cold and reports a mean has folded a one-off warm-up into every
per-query number. Also re-measure the reranker's own arm the same way — nothing here establishes
that its 42x was warm either, and it was taken under the same conditions.
## Measurement 2026-08-07 (later) — the clean A/B this file could not previously produce

Re-measured after the sparse re-enable (`da5176d5`) and the full `--force` rebuild (100% sparse
coverage, 8.06 min). Both arms: same freshly rebuilt index, same binary (`cargo rb`,
`server-stack`), same 25-TC built-in suite, back to back, **differing in exactly one dimension**.
That is the thing this file previously could not do — the manual's own callout says the original
arms "differ in four dimensions, so it establishes the latency cost but **not** a score
regression." This one can.

| arm | score | warm median latency | warm mean | reranker container lines |
|---|---|---|---|---|
| reranker ON (shipping config) | **23**/75 | **1559 ms** | 1541 ms | **+3553** |
| reranker OFF | **26**/75 | **990 ms** | 972 ms | +2 |

Method notes that matter:

- **The arms were verified to differ, not assumed to.** Arm B disables the reranker by pointing
  `CODESCOUT_RERANKER_URL` at a dead port, landing in `search_in`'s `rerank_degraded` branch — the
  same path a user with no reranker gets. If the child's startup dotenv had overridden the injected
  env var, arm B would have been silently identical to arm A and the comparison a no-op. The
  reranker container's request count (+3553 vs +2) is the independent check that it did not.
- **First query excluded from both** (W-14). The harness's own `p50` includes it; the medians above
  do not. Cold first queries were 1068 ms (on) and 889 ms (off).

### What this establishes, and what it does not

**The 42x in this file's title is wrong by a factor of ~26. The real figure is 1.6x.** The
reranker's *absolute* marginal cost is 1559 - 990 = **~569 ms per query**. What changed is the
denominator: the original 42x was a ratio against a pure-dense baseline with sparse disabled, and
sparse fusion is itself expensive, so the same absolute cost is now a much smaller multiple. A
ratio is only as stable as what it is divided by, and this file's headline number was a statement
about the baseline as much as about the reranker.

**The score regression is now established rather than merely suspected: 23 vs 26, so the reranker
costs 3 points.** Per-TC, it helped 4 and hurt 5 — TC-05, TC-07, TC-11, TC-20 improved; TC-03,
TC-09, TC-12, TC-17, TC-25 degraded, with TC-17 going 3 -> 0. On a 25-TC suite a 3-point net is
not a large effect and should not be reported as one. The defensible claim is the weaker and
sufficient one: **the reranker does not measurably improve retrieval on this suite, and it costs
~569 ms per query.** It is not a trade-off, it is a coin flip with a price.

**NOT established: that the manual's stage table is wrong.** Tempting, and wrong to claim. The
table's `End-to-end semantic_search ~125 ms (GPU)` is a retrieval-stage figure; the numbers above
are full **MCP round-trip** latency measured by the Python harness — JSON-RPC over stdio, tool
dispatch, overfetch of 20 candidates with content, and OutputGuard formatting all included. Those
are different quantities and comparing them would be the same category error this file already made
once.

### An open question worth its own investigation

The measured stages do not add up to the measured whole, and the gap is large. Sparse embed is
16.8 ms warm (measured directly from the container's own `embed_sparse` span), dense should be
~5 ms, Qdrant hybrid ~10 ms — call it ~32 ms of retrieval. Arm B's end-to-end is **990 ms**. So
roughly **950 ms is somewhere other than the retrieval stages**, and nothing here says where.
Candidates, none tested: MCP stdio round-trip, per-candidate content transfer at overfetch 20,
OutputGuard formatting, project activation state. Worth a `search_in` timer breakdown (the code
already has `timer.lap("vector_query")` / `lap("rerank")` seams) before anyone optimises the
retrieval legs, which on this evidence are not where the time goes.
## Resume

**2026-08-06 verify-open pass.** One item from the *Fix* section was actionable without
deciding between options 1-3, and is done: `docs/manual/src/concepts/retrieval-stack.md`
§ *Reranker* now carries a callout that the latency column is **per serving runtime, not
per model**, naming the p95 3091 ms measured on the Q4_K_M/llama-server swap and telling
AMD-profile readers to budget from that rather than the TEI row.

**The `~80 ms` figure itself was deliberately NOT changed**, and that is a correction to
this file's own closing instruction ("That figure needs correcting regardless"). That line
predates the CORRECTED note at the top of the Summary and does not survive it:

- The table row is explicitly labelled **TEI**, and the 3091 ms was measured on
  **llama-server/GGUF**. A measurement of one runtime does not falsify a figure for
  another.
- The two available TEI numbers disagree in a direction that cannot be reconciled by
  picking one: `docs/trackers/archive/retrieval-benchmark.md` records TEI at **p50 ~150 ms**,
  while the manual claims **p95 ~80 ms**. A p95 below a p50 for the same deployment is
  impossible, so at least one is from a different configuration — and nothing on hand says
  which.

Editing the number would have replaced a possibly-stale figure with a guess. The callout
fixes the actual reader hazard (someone on llama-server budgeting 80 ms) while leaving the
number for whoever re-measures TEI.

**Still blocked on a decision, which is the maintainer's:** options 1-3 in *Fix* trade
latency against a reranking benefit that the retraction leaves unmeasured. Nothing should
be defaulted on or off until one arm matching the **live** config (dense + sparse + rerank
— the third arm, never benchmarked) is measured. Note also that `.env.gpu` edits do not
reach running MCP servers, which carry the env Claude Code launched them with; that is the
same drift class as the now-archived
`docs/issues/archive/2026-07-25-env-copy-flow-stale-model-dir.md`.

The score and latency questions are settled **for the dense-only arm** (4 runs each, zero score
variance). Three things remain — note that item 0 was discovered while trying to apply the fix
and changes what this bug can claim:

0. **Measure the arm that is actually live: dense + sparse + rerank.** The live MCP servers have
   sparse enabled and rerank enabled; neither of the two arms benchmarked here matches that.
   The concurrent session's single-run figure for fusion+rerank is 34/75. To settle the
   reranker's value for the running system, index a second collection with sparse ENABLED and
   run both rerank arms against it. Until then, the 42× latency claim is established only for
   dense-only — though the mechanism (20 cross-encoder passes per query) is configuration
   independent, so the latency finding is very likely to hold under fusion too. The *score*
   finding may not.

1. **Re-test the reranker under sparse fusion**, if the sparse leg is ever re-enabled. Everything
   here was measured with `CODESCOUT_DISABLE_SPARSE=1`. A cross-encoder reordering hybrid
   candidates is a different problem from reordering pure-dense ones, and the conclusion could
   flip. The re-enable path is documented in `.env.gpu`: drop the flag, start `sparse-gpu`, then
   **reindex with force** — chunks written while the flag was set carry an empty sparse vector
   and will never match.
2. **Correct `docs/manual/src/concepts/retrieval-stack.md`'s "~80ms p95" claim** for this
   reranker. Measured p95 is 1994-3091 ms depending on the run — 25× to 38× the documented
   figure. That number is wrong regardless of which configuration is chosen.

Methodological note for whoever repeats this: both arms must run against the **same populated
collection**, and the sparse-disable state must be recorded in the label. Two separate
measurements in this session were initially mis-attributed because the ambient env had changed
underneath them — once for `DEFAULT_INFLIGHT` (measured while four duplicate indexers competed)
and once for indexing throughput (20.1 chunks/s here vs 4.4 on another corpus, which looked like
a corpus effect and was actually the sparse leg being disabled).
## References

- `src/retrieval/search.rs:24` — `overfetch: limit * 2`, the cost amplifier
- `src/retrieval/search.rs:84-110` — the rerank step and its graceful-degrade path
- `scripts/run-tc-benchmark.sh`, `scripts/run-tc-benchmark.py` — the 25-TC harness
- `docs/research/2026-05-06-retrieval-stack-benchmark.md` — Phase 5.5/6; records p50 169 ms
  without a reranker, and the explicit "re-test before committing to it for default" note
- `docs/issues/archive/2026-07-27-reranker-gpu-tei-cuda-oom.md` — getting the reranker to run at all
- `docs/manual/src/concepts/retrieval-stack.md` — carries the incorrect "~80ms p95" claim
- commit `4036bb9a` — made the reranker the `gpu`-profile default
